use std::collections::BTreeMap;

use laravel::cache::{self, LockTimeout};
use laravel::time::{SignedDuration, Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::Scope;
use crate::middleware::{LOCK_PREFIX, Owner, RESPONSE_PREFIX};

// The index lists stored responses by owner, so they can be listed and forgotten. Each owner's
// entries live under one key, and a registry records every owner with its latest expiration.
// Writers take the owner's lock before the registry's.
const REGISTRY_KEY: &str = "idempotent-index:scopes";
const ENTRY_PREFIX: &str = "idempotent-index:";
const REGISTRY_LOCK: &str = "idempotent-index-lock";
const OWNER_LOCK_PREFIX: &str = "idempotent-index-lock:scope:";

/// A stored response, as [`entries`] lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Entry {
    /// The scope the key belongs to.
    pub scope: Scope,
    /// The user ID or IP address the key belongs to, or `None` in the global scope.
    pub identifier: Option<String>,
    /// The idempotency key the client sent.
    pub key: String,
    /// The route's domain and URI pattern.
    pub route: String,
    /// The request method.
    pub method: String,
    /// The stored response's status code.
    pub status: u16,
    /// When the response was stored.
    pub created_at: Timestamp,
    /// When the response stops being replayed.
    pub expires_at: Timestamp,
}

type Entries = BTreeMap<String, Entry>;
type Registry = BTreeMap<String, Timestamp>;

/// Returns every stored response that hasn't expired.
///
/// # Errors
///
/// Fails when the cache can't be read, or when an index lock stays busy for five seconds.
pub async fn entries() -> laravel::Result<Vec<Entry>> {
    let mut all = Vec::new();
    for owner in owners().await? {
        all.extend(entries_of(&owner).await?);
    }

    Ok(all)
}

/// Returns the stored responses of one owner: a user ID in [`Scope::User`], an IP address in
/// [`Scope::Ip`], or any identifier in [`Scope::Global`].
///
/// # Errors
///
/// Fails as [`entries`] does.
pub async fn entries_for(scope: Scope, identifier: &str) -> laravel::Result<Vec<Entry>> {
    entries_of(&Owner::new(scope, identifier)).await
}

/// Removes the stored responses of one owner, so their keys run again, and returns how many it
/// removed.
///
/// # Errors
///
/// Fails when the cache can't be changed, or when an index lock stays busy for five seconds.
pub async fn forget(scope: Scope, identifier: &str) -> laravel::Result<usize> {
    forget_where(&Owner::new(scope, identifier), &|_| true).await
}

/// Removes the stored responses for an idempotency key in every scope, and returns how many it
/// removed.
///
/// # Errors
///
/// Fails as [`forget`] does.
pub async fn forget_key(key: &str) -> laravel::Result<usize> {
    forget_each(&|entry| entry.key == key).await
}

/// Removes every stored response, and returns how many it removed.
///
/// # Errors
///
/// Fails as [`forget`] does.
pub async fn flush() -> laravel::Result<usize> {
    forget_each(&|_| true).await
}

/// Adds an entry to the index. Indexing is bookkeeping, so when a lock stays busy it skips the
/// entry: the response is still replayed, but the commands don't list it.
pub(crate) async fn remember(owner: &Owner, storage_key: String, entry: Entry) -> laravel::Result<()> {
    let name = &owner.to_string();
    let result = with_lock(&owner_lock(name), move || async move {
        with_lock(REGISTRY_LOCK, move || async move {
            let mut entries = unexpired(load(name).await?);
            entries.insert(storage_key, entry);
            save(name, &entries).await
        })
        .await
    })
    .await;

    match result {
        Err(error) if error.is::<LockTimeout>() => Ok(()),
        other => other,
    }
}

async fn entries_of(owner: &Owner) -> laravel::Result<Vec<Entry>> {
    let name = &owner.to_string();
    with_lock(&owner_lock(name), || async {
        let entries = load(name).await?;
        let stored = entries.len();
        let active = unexpired(entries);
        if active.len() != stored {
            with_lock(REGISTRY_LOCK, || save(name, &active)).await?;
        }

        Ok(active.into_values().collect())
    })
    .await
}

async fn forget_each(matches: &(dyn Fn(&Entry) -> bool + Sync)) -> laravel::Result<usize> {
    let mut removed = 0;
    for owner in owners().await? {
        removed += forget_where(&owner, matches).await?;
    }

    Ok(removed)
}

/// Removes an owner's matching entries and their responses. Each response is deleted before its
/// entry, so a failed delete leaves the entry listed for another try.
async fn forget_where(owner: &Owner, selects: &(dyn Fn(&Entry) -> bool + Sync)) -> laravel::Result<usize> {
    let name = &owner.to_string();
    with_lock(&owner_lock(name), || async {
        let mut entries = load(name).await?;
        let matched: Vec<String> = entries
            .iter()
            .filter(|(_, entry)| selects(entry))
            .map(|(storage_key, _)| storage_key.clone())
            .collect();
        if matched.is_empty() && !entries.is_empty() {
            return Ok(0);
        }

        let (mut removed, mut failed) = (0, None);
        for storage_key in &matched {
            if let Err(error) = forget_response(storage_key).await {
                failed = Some(error);
                break;
            }
            entries.remove(storage_key);
            removed += 1;
        }
        with_lock(REGISTRY_LOCK, || save(name, &entries)).await?;

        failed.map_or(Ok(removed), Err)
    })
    .await
}

async fn forget_response(storage_key: &str) -> laravel::Result<()> {
    cache::forget(&format!("{RESPONSE_PREFIX}{storage_key}")).await?;
    cache::lock(&format!("{LOCK_PREFIX}{storage_key}"), 1.seconds())?
        .force_release()
        .await
}

async fn owners() -> laravel::Result<Vec<Owner>> {
    let registry = with_lock(REGISTRY_LOCK, load_registry).await?;

    Ok(registry.keys().filter_map(|name| Owner::parse(name)).collect())
}

async fn with_lock<T, F, Fut>(name: &str, callback: F) -> laravel::Result<T>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = laravel::Result<T>>,
{
    let lock = cache::lock(name, 1.minutes())?;
    lock.block(5.seconds()).get(callback).await
}

fn owner_lock(name: &str) -> String {
    format!("{OWNER_LOCK_PREFIX}{name}")
}

async fn load(name: &str) -> laravel::Result<Entries> {
    Ok(cache::get(&format!("{ENTRY_PREFIX}{name}")).await?.unwrap_or_default())
}

/// Stores an owner's entries until the last one expires and keeps the registry in step. The
/// caller holds both locks.
async fn save(name: &str, entries: &Entries) -> laravel::Result<()> {
    let mut registry = load_registry().await?;
    let key = format!("{ENTRY_PREFIX}{name}");

    if let Some(latest) = entries.values().map(|entry| entry.expires_at).max() {
        cache::put(&key, entries, remaining(latest)).await?;
        registry.insert(name.to_owned(), latest);
    } else {
        cache::forget(&key).await?;
        registry.remove(name);
    }

    save_registry(registry).await
}

async fn load_registry() -> laravel::Result<Registry> {
    Ok(cache::get(REGISTRY_KEY).await?.unwrap_or_default())
}

async fn save_registry(mut registry: Registry) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    registry.retain(|_, expires_at| *expires_at > now);

    match registry.values().max().copied() {
        Some(latest) => cache::put(REGISTRY_KEY, &registry, remaining(latest)).await,
        None => cache::forget(REGISTRY_KEY).await.map(drop),
    }
}

fn unexpired(mut entries: Entries) -> Entries {
    let now = laravel::now().timestamp();
    entries.retain(|_, entry| entry.expires_at > now);
    entries
}

/// How long until `until`, and at least a second, because caches round shorter lifetimes away.
fn remaining(until: Timestamp) -> SignedDuration {
    until
        .duration_since(laravel::now().timestamp())
        .max(SignedDuration::from_secs(1))
}
