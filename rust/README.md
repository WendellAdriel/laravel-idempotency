<div align="center">
    <img src="https://github.com/wendelladriel/laravel-idempotency/raw/main/docs/public/icon.png" alt="Idempotency for Laravel Rust" height="160"/>
    <p>
        <h1>Idempotency for Laravel Rust</h1>
        HTTP idempotency middleware for Laravel Rust applications
    </p>
</div>

<p align="center">
    <a href="https://crates.io/crates/laravel-rust-idempotency"><img src="https://img.shields.io/crates/v/laravel-rust-idempotency.svg?style=flat-square" alt="Crates.io"></a>
    <a href="https://docs.rs/laravel-rust-idempotency"><img src="https://img.shields.io/docsrs/laravel-rust-idempotency?style=flat-square" alt="docs.rs"></a>
    <a href="https://github.com/wendelladriel/laravel-idempotency/actions/workflows/rust.yml"><img alt="Rust workflow status" src="https://img.shields.io/github/actions/workflow/status/wendelladriel/laravel-idempotency/rust.yml?branch=main&label=Rust&style=flat-square"></a>
    <a href="https://laravel-idempotency.wendelladriel.com/rust/overview"><img src="https://img.shields.io/badge/docs-website-blue?logo=readthedocs&style=flat-square" alt="Documentation"></a>
</p>

## Installation

The crate requires Rust 1.99 or higher and Laravel Rust 0.4.

Add the crate to a Laravel Rust application:

```shell
cargo add laravel-rust-idempotency
```

Register the service provider in `src/app.rs`:

```rust
Application::configure().with_providers(|providers| {
    providers.add(laravel_idempotency::IdempotencyServiceProvider);
})
```

## Usage

Add the `Idempotent` middleware to the routes that create or update data:

```rust
use laravel_idempotency::Idempotent;

route.post("/orders", orders::store).middleware(Idempotent::new());
```

A retry with the same `Idempotency-Key` header and the same payload gets the stored response back with `Idempotency-Replayed: true`. A reused key with another payload gets `422`, a missing key gets `400`, and a retry while the first request still runs gets `409` with `Retry-After`.

Chain builder methods to change one route:

```rust
use laravel::time::ToSpan;
use laravel_idempotency::{Category, Idempotent, Scope};

route.post("/payments", payments::store).middleware(
    Idempotent::new()
        .ttl(24.hours())
        .scope(Scope::Ip)
        .dont_cache([Category::ServerError]),
);
```

Forms send the key in a hidden input that the `idempotency_field()` MiniJinja function renders. The `idempotency:list` and `idempotency:forget` commands list and remove stored responses.

Read the full documentation at [laravel-idempotency.wendelladriel.com/rust](https://laravel-idempotency.wendelladriel.com/rust/overview).

## Releases

Releases are tagged `rust/vX.Y.Z`, because the crate lives in the `rust` directory of this repository.

## License

Idempotency for Laravel Rust is open-sourced software licensed under the [MIT license](LICENSE.md).
