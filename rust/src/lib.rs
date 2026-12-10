//! Safe retries for `POST`, `PUT`, and `PATCH` requests in a Laravel for Rust application.
//!
//! A client sends a key in the `Idempotency-Key` header. The first response for that key is
//! stored, and every retry with the same key gets the stored response back instead of running the
//! handler again.
//!
//! Register the provider in `src/app.rs`, then add [`Idempotent`] to the routes it protects:
//!
//! ```no_run
//! use laravel::Application;
//! use laravel_idempotency::IdempotencyServiceProvider;
//!
//! Application::configure().with_providers(|providers| {
//!     providers.add(IdempotencyServiceProvider);
//! });
//! ```
//!
//! ```
//! # use laravel::routing::Router;
//! use laravel_idempotency::Idempotent;
//!
//! # async fn store() {}
//! # fn routes(route: &mut Router) {
//! route.post("/orders", store).middleware(Idempotent::new());
//! # }
//! ```

mod commands;
mod config;
mod index;
mod middleware;
mod provider;
mod store;

pub use self::config::{Category, IdempotencyConfig, InvalidScope, Scope};
pub use self::index::{Entry, entries, entries_for, flush, forget, forget_key};
pub use self::middleware::Idempotent;
pub use self::provider::IdempotencyServiceProvider;

/// Returns a new random idempotency key for a client to send.
///
/// ```
/// let key = laravel_idempotency::key();
///
/// assert_eq!(key.len(), 64);
/// ```
#[must_use]
pub fn key() -> String {
    laravel::str::random(64)
}

/// Returns a hidden form input that carries an idempotency key, so a form submitted twice is
/// processed once. It uses `key` when given, or a new [`key`].
///
/// # Panics
///
/// Panics outside an application, because the input's name comes from [`IdempotencyConfig`].
#[must_use]
pub fn field(key: Option<&str>) -> String {
    let config = laravel::config();
    let input = &config.section::<IdempotencyConfig>().input;
    let value = key.map_or_else(self::key, str::to_owned);

    format!(
        r#"<input type="hidden" name="{}" value="{}" autocomplete="off">"#,
        escape(input),
        escape(&value)
    )
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}
