# Configuration

- [Introduction](#introduction)
- [Changing settings in code](#changing-settings-in-code)
- [Time to live](#time-to-live)
- [Required key](#required-key)
- [Scope](#scope)
- [Header name](#header-name)
- [Request input name](#request-input-name)
- [Stored response categories](#stored-response-categories)
- [Lock timeout](#lock-timeout)

## Introduction

Idempotency for Laravel Rust reads its settings into the `IdempotencyConfig` config section from environment variables. Every variable is optional:

```ini
IDEMPOTENCY_TTL=3600
IDEMPOTENCY_REQUIRED=true
IDEMPOTENCY_SCOPE=user
IDEMPOTENCY_HEADER=Idempotency-Key
IDEMPOTENCY_INPUT=_idempotency_key
IDEMPOTENCY_LOCK_TIMEOUT=10
```

The values above are the defaults. The application refuses to boot when a value is invalid, and the error names the variable to fix.

## Changing settings in code

You may change any field of the section in `src/app.rs`, after the environment is read:

```rust
use laravel::Application;
use laravel::time::ToSpan;
use laravel_idempotency::{Category, IdempotencyConfig};

Application::configure().with_config(|config, _| {
    let idempotency = config.section_mut::<IdempotencyConfig>();
    idempotency.ttl = 24.hours().into();
    idempotency.dont_cache = vec![Category::ServerError];
});
```

The service provider validates the result when the application boots, so code that sets `ttl` to zero also stops the application.

## Time to live

`ttl` defines how long a stored response is replayed. `IDEMPOTENCY_TTL` sets it in seconds:

```ini
IDEMPOTENCY_TTL=3600
```

Use a value long enough for the retry window your clients need. After the TTL expires, the same key starts a new request. The TTL must be at least one second.

## Required key

`required` decides whether protected requests must carry a key in the configured header or request input:

```ini
IDEMPOTENCY_REQUIRED=true
```

When it is on, a request without a key gets `400 Bad Request`. When it is off, requests without a key run as usual and nothing is stored.

## Scope

`scope` decides whose requests share keys:

```ini
IDEMPOTENCY_SCOPE=user
```

Supported values are `user`, `ip`, and `global`. See [scopes](../basics/scopes.md) for the behavior of each one.

## Header name

`header` is the request header that carries the key:

```ini
IDEMPOTENCY_HEADER=Idempotency-Key
```

If your client sends `X-Idempotency-Key`, set `IDEMPOTENCY_HEADER=X-Idempotency-Key`, or set the header on a single route. The value must be a valid HTTP header name.

## Request input name

`input` is the query string, form, or JSON field the middleware reads when the header is missing:

```ini
IDEMPOTENCY_INPUT=_idempotency_key
```

The default matches the hidden input that the `idempotency_field()` view function renders. The header takes precedence when both carry a key.

## Stored response categories

`dont_cache` lists the response categories the middleware does not store. It is empty by default, so every response is stored. Each `Category` variant covers one status range:

| Variant | Status codes |
| --- | --- |
| `Category::Informational` | `1xx` |
| `Category::Success` | `2xx` |
| `Category::Redirection` | `3xx` |
| `Category::ClientError` | `4xx` |
| `Category::ServerError` | `5xx` |

When a response's category is in `dont_cache`, the middleware leaves the key untouched. The client may retry with the same key, and the handler runs again. The [maintenance index](../operations/maintenance-commands.md) does not list responses that were not stored.

A request that fails validation otherwise holds its key for the whole TTL. Sending the corrected payload with the same key returns `422 Unprocessable Entity`, because the request data no longer matches, even though the operation never happened. Skip `ClientError` to free the key for those retries:

```rust
config.section_mut::<IdempotencyConfig>().dont_cache = vec![Category::ClientError, Category::ServerError];
```

There is no environment variable for `dont_cache`. Set it in code, or per route with `Idempotent::dont_cache`.

The middleware only stores responses whose body is in memory. Streams and files run again on every retry and carry no `Idempotency-Replayed` header, whatever their category. So does any response without a body, except a `1xx`, `204`, or `3xx` response. Do not rely on the middleware to prevent repeated side effects on endpoints that return these responses.

## Lock timeout

`lock_timeout` is how long a request holds its key while the handler runs. `IDEMPOTENCY_LOCK_TIMEOUT` sets it in seconds:

```ini
IDEMPOTENCY_LOCK_TIMEOUT=10
```

Increase it for endpoints with long processing times. If the lock expires before the handler finishes, a matching request may run concurrently. The lock timeout must be at least one second.
