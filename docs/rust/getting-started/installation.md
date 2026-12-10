# Installation

- [Requirements](#requirements)
- [Installing Idempotency for Laravel Rust](#installing-idempotency-for-laravel-rust)
- [Registering the service provider](#registering-the-service-provider)
- [Features](#features)
- [Next steps](#next-steps)

## Requirements

Idempotency for Laravel Rust requires Rust 1.99 or higher and Laravel Rust `0.3`.

## Installing Idempotency for Laravel Rust

You may add Idempotency for Laravel Rust to a Laravel Rust application with Cargo:

```shell
cargo add laravel-rust-idempotency
```

The package is named `laravel-rust-idempotency`, and your code imports it as `laravel_idempotency`. It lives in the `rust` directory of the repository, so its releases are tagged `rust/vX.Y.Z`.

## Registering the service provider

Add `IdempotencyServiceProvider` to the application's providers in `src/app.rs`:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_idempotency::IdempotencyServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(IdempotencyServiceProvider);
        })
        // ...
}
```

The service provider registers three things:

- the `IdempotencyConfig` config section, read from the `IDEMPOTENCY_*` environment variables
- the `idempotency:list` and `idempotency:forget` console commands
- the `idempotency_field()` view function for MiniJinja views

If a setting is invalid, such as `IDEMPOTENCY_TTL=0`, the application refuses to boot and names the variable to fix.

## Features

The `minijinja` feature is on by default and registers the `idempotency_field()` view function. An application that does not render MiniJinja views may turn it off:

```toml
[dependencies]
laravel-rust-idempotency = { version = "0.1", default-features = false }
```

The `laravel_idempotency::field` function stays available without the feature.

## Next steps

After installation, review the [configuration options](configuration.md), choose a [scope](../basics/scopes.md), and add the `Idempotent` middleware to the routes that need safe retries.
