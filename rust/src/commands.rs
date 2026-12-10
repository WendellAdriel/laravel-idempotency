use std::time::Duration;

use laravel::console::{Console, command};
use laravel::time::ExactDuration;

use crate::{Entry, Scope, index};

/// The exit code for a usage mistake, as clap uses for invalid arguments.
const USAGE: u8 = 2;

/// List the stored idempotent responses, newest first.
#[command("idempotency:list")]
pub async fn list(
    /// Show one scope: user, ip, or global.
    #[arg(long)]
    scope: Option<Scope>,
    /// Show one user ID or IP address within --scope.
    #[arg(long)]
    id: Option<String>,
    /// Show at most this many rows.
    #[arg(long, default_value_t = 50, allow_negative_numbers = true)]
    limit: i64,
    console: &mut Console,
) -> laravel::Result<u8> {
    let id = id.filter(|id| !id.is_empty());
    let mut entries = match (scope, &id) {
        (None, _) => index::entries().await?,
        (Some(scope), Some(id)) => index::entries_for(scope, id).await?,
        (Some(Scope::Global), None) => index::entries_for(Scope::Global, "").await?,
        (Some(scope), None) => {
            let mut all = index::entries().await?;
            all.retain(|entry| entry.scope == scope);
            all
        }
    };
    if entries.is_empty() {
        console.line("No idempotent entries cached.");
        return Ok(0);
    }
    let Some(limit) = usize::try_from(limit).ok().filter(|&limit| limit > 0) else {
        console.line("Nothing to display.");
        return Ok(0);
    };

    entries.sort_by_key(|entry| std::cmp::Reverse(entry.created_at));
    let total = entries.len();
    entries.truncate(limit);
    let shown = entries.len();

    console.table(
        [
            "Scope",
            "Identifier",
            "Idempotency Key",
            "Route",
            "Method",
            "Status",
            "Created At",
            "Expires In",
        ],
        entries.into_iter().map(row),
    );
    console.line(format!("Showing {shown} of {total} entries."));

    Ok(0)
}

/// Remove stored idempotent responses by scope, client key, or all at once.
#[command("idempotency:forget")]
pub async fn forget(
    /// Remove every stored response.
    #[arg(long)]
    all: bool,
    /// Remove one scope's responses: user, ip, or global.
    #[arg(long)]
    scope: Option<Scope>,
    /// The user ID or IP address whose responses --scope removes.
    #[arg(long)]
    id: Option<String>,
    /// Remove the responses for this idempotency key in every scope.
    #[arg(long)]
    key: Option<String>,
    /// Remove every response without asking first.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let (id, key) = (id.filter(|id| !id.is_empty()), key.filter(|key| !key.is_empty()));
    let removed = match (all, scope, key) {
        (false, None, Some(key)) => index::forget_key(&key).await?,
        (false, Some(Scope::Global), None) => index::forget(Scope::Global, "").await?,
        (false, Some(scope), None) => {
            let Some(id) = id else {
                console.error(format!("Pass --id with --scope={scope}."));
                return Ok(USAGE);
            };
            index::forget(scope, &id).await?
        }
        (true, None, None) => {
            if !force
                && !console
                    .confirm("Remove every stored idempotent response?")
                    .default(false)
                    .await?
            {
                console.line("Aborted.");
                return Ok(0);
            }
            index::flush().await?
        }
        _ => {
            console.error("Pass exactly one of --all, --scope, or --key.");
            return Ok(USAGE);
        }
    };

    console.success(format!("Removed {removed} idempotent entries."));
    Ok(0)
}

fn row(entry: Entry) -> [String; 8] {
    let left = entry.expires_at.duration_since(laravel::now().timestamp());
    let left = Duration::try_from(left).unwrap_or_default();

    [
        entry.scope.to_string(),
        entry.identifier.unwrap_or_else(|| "-".to_owned()),
        entry.key,
        entry.route,
        entry.method,
        entry.status.to_string(),
        entry.created_at.strftime("%Y-%m-%d %H:%M:%S").to_string(),
        ExactDuration::from(Duration::from_secs(left.as_secs())).to_string(),
    ]
}
