# Scopes

- [Introduction](#introduction)
- [User scope](#user-scope)
- [IP scope](#ip-scope)
- [Global scope](#global-scope)
- [Choosing a scope](#choosing-a-scope)

## Introduction

Scopes decide whose requests share idempotency keys. The same key may belong to different users or clients, depending on the scope.

Idempotency for Laravel Rust supports three scopes:

| Scope | Variant | Behavior |
| --- | --- | --- |
| `user` | `Scope::User` | Keys belong to the logged-in user. Guest requests fall back to the client IP address. |
| `ip` | `Scope::Ip` | Keys belong to the client IP address. |
| `global` | `Scope::Global` | Every client shares keys. |

## User scope

The `user` scope is the default. It keys requests by the ID of the user that the application's auth guard finds for the request, so two users may send the same key without colliding.

A guest request has no user, so the middleware keys it by the client IP address and lists it under the `ip` scope.

The scope uses the user's ID without the user type. If an application logs in two user types, such as `Admin` and `User`, an admin and a user with the same ID share keys.

## IP scope

The `ip` scope keys requests by the client IP address that `request.ip()` returns. Use it for endpoints without authentication that still need to stop duplicate submissions from one client.

Behind a load balancer or proxy, call `trust_proxies` in the application's middleware configuration so `request.ip()` returns the client address. Otherwise every client shares the proxy's address and its keys.

## Global scope

The `global` scope shares keys between every user and IP address. Use it only when a key names one operation for everyone, such as a webhook event ID from a trusted provider.

## Choosing a scope

Use `user` for authenticated endpoints, `ip` for guest forms, and `global` for identifiers that a provider guarantees to be unique.

You may set the default scope with `IDEMPOTENCY_SCOPE`, or set it for a single route:

```rust
use laravel_idempotency::{Idempotent, Scope};

route
    .post("/webhooks/payment", webhooks::payment)
    .middleware(Idempotent::new().scope(Scope::Global));
```

`Scope` implements `FromStr` and `Display`, so `"global".parse::<Scope>()` reads a scope from a string. Any value other than `user`, `ip`, or `global` returns an `InvalidScope` error.
