use laravel::cache;
use laravel::http::{Method, Middleware, Next, Request, Response, StatusCode, header};
use laravel::time::ExactDuration;
use laravel_http::http::identity::Identify;
use serde_json::{Map, Value};

use crate::index::{self, Entry};
use crate::store::{self, StoredResponse};
use crate::{Category, IdempotencyConfig, Scope};

pub(crate) const RESPONSE_PREFIX: &str = "idempotent-response:";
pub(crate) const LOCK_PREFIX: &str = "idempotent-lock:";

/// Stores the first response for each idempotency key and replays it for every retry with the
/// same key. It only acts on `POST`, `PUT`, and `PATCH` requests. Each setting a route leaves
/// unset comes from [`IdempotencyConfig`]:
///
/// ```
/// # use laravel::routing::Router;
/// use laravel::time::ToSpan;
/// use laravel_idempotency::{Category, Idempotent};
///
/// # async fn store() {}
/// # fn routes(route: &mut Router) {
/// route.post("/orders", store).middleware(Idempotent::new());
/// route.post("/payments", store).middleware(
///     Idempotent::new().ttl(24.hours()).dont_cache([Category::ServerError]),
/// );
/// # }
/// ```
///
/// A retry whose payload differs from the first request's gets a `422`, and a retry that arrives
/// while the first request still runs gets a `409` with a `Retry-After` header. Replayed
/// responses carry `Idempotency-Replayed: true`.
///
/// Only responses whose body is in memory are stored. Streams and files run again on every
/// retry, as does any response other than a `1xx`, `204`, or `3xx` that has no body.
///
/// The middleware locks each key through the default cache store, so servers that share keys must
/// share a store, such as `database` or `redis`.
#[derive(Debug, Clone, Default)]
#[must_use = "the middleware does nothing unless it's added to a route"]
pub struct Idempotent {
    ttl: Option<ExactDuration>,
    required: Option<bool>,
    scope: Option<Scope>,
    header: Option<String>,
    lock_timeout: Option<ExactDuration>,
    dont_cache: Option<Vec<Category>>,
}

impl Idempotent {
    /// The middleware with the application's settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replay responses for this long instead of [`IdempotencyConfig::ttl`].
    pub fn ttl(mut self, ttl: impl Into<ExactDuration>) -> Self {
        self.ttl = Some(ttl.into());
        self
    }

    /// Answer requests without a key with a `400`, whatever [`IdempotencyConfig::required`] says.
    pub const fn required(mut self) -> Self {
        self.required = Some(true);
        self
    }

    /// Let requests without a key run as usual, whatever [`IdempotencyConfig::required`] says.
    pub const fn optional(mut self) -> Self {
        self.required = Some(false);
        self
    }

    /// Share keys within `scope` instead of [`IdempotencyConfig::scope`].
    pub const fn scope(mut self, scope: Scope) -> Self {
        self.scope = Some(scope);
        self
    }

    /// Read the key from this header instead of [`IdempotencyConfig::header`].
    pub fn header(mut self, header: impl Into<String>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// Hold each key for this long while its request runs, instead of
    /// [`IdempotencyConfig::lock_timeout`].
    pub fn lock_timeout(mut self, timeout: impl Into<ExactDuration>) -> Self {
        self.lock_timeout = Some(timeout.into());
        self
    }

    /// Don't store responses in these categories, instead of the ones in
    /// [`IdempotencyConfig::dont_cache`]. An empty list stores every response.
    pub fn dont_cache(mut self, categories: impl IntoIterator<Item = Category>) -> Self {
        self.dont_cache = Some(categories.into_iter().collect());
        self
    }

    fn resolve(&self, config: &IdempotencyConfig) -> IdempotencyConfig {
        let mut resolved = config.clone();
        if let Some(ttl) = self.ttl {
            resolved.ttl = ttl;
        }
        if let Some(required) = self.required {
            resolved.required = required;
        }
        if let Some(scope) = self.scope {
            resolved.scope = scope;
        }
        if let Some(header) = &self.header {
            resolved.header.clone_from(header);
        }
        if let Some(timeout) = self.lock_timeout {
            resolved.lock_timeout = timeout;
        }
        if let Some(categories) = &self.dont_cache {
            resolved.dont_cache.clone_from(categories);
        }
        resolved
    }
}

impl Middleware for Idempotent {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if !matches!(*request.method(), Method::POST | Method::PUT | Method::PATCH) {
            return Ok(next.run(request).await);
        }

        let config = self.resolve(laravel::config().section::<IdempotencyConfig>());
        let problems = config.problems();
        if !problems.is_empty() {
            return Err(laravel::Error::msg(format!(
                "the route's idempotency settings are invalid: {}",
                problems.join("; ")
            )));
        }

        // The body may carry the key, and the fingerprint needs it either way...
        let (request, multipart) = store::load_input(request, &config.input).await?;

        let Some(client_key) = client_key(&request, &config) else {
            if config.required {
                return Err(laravel::abort_with(
                    StatusCode::BAD_REQUEST,
                    format!("Missing required header: {}", config.header),
                ));
            }
            return Ok(next.run(request).await);
        };

        let owner = Owner::of(&request, config.scope).await?;
        let storage_key = store::storage_key(&request, &owner.to_string(), &config.header, &client_key);
        let fingerprint = store::fingerprint(&request, &config.input, multipart.as_deref())?;

        if let Some(response) = replay(&storage_key, &fingerprint).await? {
            return Ok(response);
        }

        let lock = cache::lock(&format!("{LOCK_PREFIX}{storage_key}"), *config.lock_timeout)?;
        if !lock.acquire().await? {
            return Err(laravel::abort_with(
                StatusCode::CONFLICT,
                "A request with this idempotency key is currently being processed.",
            )
            .with_header(header::RETRY_AFTER, "1"));
        }

        // A retry may have missed the cache just before the first request stored its response
        // and released the lock.
        let replayed = match replay(&storage_key, &fingerprint).await {
            Ok(Some(response)) => Some(Ok(response)),
            Ok(None) => None,
            Err(error) => Some(Err(error)),
        };
        if let Some(result) = replayed {
            release(&lock).await;
            return result;
        }

        let pending = Pending {
            owner,
            storage_key,
            client_key,
            route: store::route_of(&request),
            method: request.method().to_string(),
        };
        // A client that disconnects drops this future, but its retry still needs the response, so
        // the handler and storing its response run in a task of their own. The framework turns a
        // handler panic into a `500` response; only a panic while storing leaves the lock to
        // expire after the lock timeout.
        laravel::task::spawn(async move {
            let response = next.run(request).await;
            let stored = remember(response, fingerprint, pending, &config).await;
            release(&lock).await;
            stored
        })
        .await?
    }
}

/// What the index records about a request once its response is stored.
struct Pending {
    owner: Owner,
    storage_key: String,
    client_key: String,
    route: String,
    method: String,
}

/// Stores the response for replay when its category is cached and its body is in memory, indexes
/// it, and returns the response to send. Failing to store only costs the replay, so errors are
/// reported rather than returned.
async fn remember(
    response: Response,
    fingerprint: String,
    pending: Pending,
    config: &IdempotencyConfig,
) -> laravel::Result<Response> {
    if config.dont_cache.contains(&Category::of(response.status())) {
        return Ok(response);
    }

    let (response, stored) = StoredResponse::capture(response, fingerprint).await?;
    let Some(stored) = stored else {
        return Ok(response);
    };
    if let Err(error) = cache::put(
        &format!("{RESPONSE_PREFIX}{}", pending.storage_key),
        &stored,
        *config.ttl,
    )
    .await
    {
        laravel::report(error);
        return Ok(response);
    }

    let now = laravel::now().timestamp();
    let entry = Entry {
        scope: pending.owner.scope,
        identifier: pending.owner.identifier.clone(),
        key: pending.client_key,
        route: pending.route,
        method: pending.method,
        status: stored.status,
        created_at: now,
        expires_at: now.checked_add(*config.ttl)?,
    };
    if let Err(error) = index::remember(&pending.owner, pending.storage_key, entry).await {
        laravel::report(error);
    }

    Ok(response)
}

/// Returns the stored response for `storage_key`, a `422` when it was stored for another
/// payload, or `None` when nothing is stored.
async fn replay(storage_key: &str, fingerprint: &str) -> laravel::Result<Option<Response>> {
    let Some(stored) = cache::get::<StoredResponse>(&format!("{RESPONSE_PREFIX}{storage_key}")).await? else {
        return Ok(None);
    };
    if stored.fingerprint != fingerprint {
        return Err(laravel::abort_with(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Idempotency key already used with different request parameters.",
        ));
    }

    stored.replay().map(Some)
}

async fn release(lock: &cache::Lock) {
    // The lock expires on its own when the release fails...
    if let Err(error) = lock.release().await {
        tracing::warn!(%error, "the idempotency lock couldn't be released");
    }
}

/// Reads the key from the header, or from the query string or body field named by the input
/// setting, for forms that send it with [`field`](crate::field).
fn client_key(request: &Request, config: &IdempotencyConfig) -> Option<String> {
    let header = request.header(config.header.as_str()).map_or_default(str::trim);
    if !header.is_empty() {
        return Some(header.to_owned());
    }

    let from_query = store::query_pairs(request)
        .into_iter()
        .find_map(|(name, value)| (name == config.input).then_some(value));
    let from_body = || {
        request
            .parse::<Map<String, Value>>()
            .ok()?
            .remove(&config.input)?
            .as_str()
            .map(str::to_owned)
    };

    from_query.or_else(from_body).filter(|key| !key.is_empty())
}

/// Whose key a request uses: a scope and, outside the global scope, the user or the client's IP
/// address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Owner {
    pub(crate) scope: Scope,
    pub(crate) identifier: Option<String>,
}

impl Owner {
    pub(crate) fn new(scope: Scope, identifier: &str) -> Self {
        let identifier = (scope != Scope::Global).then(|| identifier.to_owned());

        Self { scope, identifier }
    }

    /// Reads an owner back from its [`Display`](std::fmt::Display) form.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        if name == Scope::Global.as_str() {
            return Some(Self::new(Scope::Global, ""));
        }
        let (scope, identifier) = name.split_once(':')?;

        Some(Self::new(scope.parse().ok()?, identifier))
    }

    async fn of(request: &Request, scope: Scope) -> laravel::Result<Self> {
        if scope == Scope::Global {
            return Ok(Self {
                scope,
                identifier: None,
            });
        }
        if scope == Scope::User {
            let identify = laravel::resolve::<dyn Identify>().await?;
            if let Some(user) = identify.user_key(request).await? {
                return Ok(Self::new(scope, &user_id(&user)));
            }
        }

        Ok(Self {
            scope: Scope::Ip,
            identifier: Some(request.ip().to_string()),
        })
    }
}

impl std::fmt::Display for Owner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.identifier {
            Some(identifier) => write!(f, "{}:{identifier}", self.scope),
            None => f.write_str(self.scope.as_str()),
        }
    }
}

/// The user's ID from a key such as `app::models::User:42`, so commands can name the user by ID
/// alone. A string ID loses its JSON quotes.
fn user_id(user_key: &str) -> String {
    let bytes = user_key.as_bytes();
    let separator = (0..bytes.len()).find(|&index| {
        bytes[index] == b':' && bytes.get(index + 1) != Some(&b':') && (index == 0 || bytes[index - 1] != b':')
    });
    let id = separator.map_or(user_key, |index| &user_key[index + 1..]);

    match serde_json::from_str::<Value>(id) {
        Ok(Value::String(id)) => id,
        _ => id.to_owned(),
    }
}
