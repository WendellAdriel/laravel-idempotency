//! Safe retries for `POST`, `PUT`, and `PATCH` requests in a Laravel for Rust application.
//!
//! A client sends a key in the `Idempotency-Key` header. The first response for that key is
//! stored, and every retry with the same key gets the stored response back instead of running the
//! handler again.
//!
//! Register the provider in `src/app.rs`:
//!
//! ```no_run
//! use laravel::Application;
//! use laravel_idempotency::IdempotencyServiceProvider;
//!
//! Application::configure().with_providers(|providers| {
//!     providers.add(IdempotencyServiceProvider);
//! });
//! ```

mod config;
mod provider;

pub use self::config::{Category, IdempotencyConfig, InvalidScope, Scope};
pub use self::provider::IdempotencyServiceProvider;
