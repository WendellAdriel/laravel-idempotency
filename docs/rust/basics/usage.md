# Usage

- [Route middleware](#route-middleware)
- [Request input](#request-input)
- [Route options](#route-options)
- [Client behavior](#client-behavior)

## Route middleware

Add the `Idempotent` middleware to the routes that create or update data:

```rust
use laravel::http::{Json, Request, StatusCode};
use laravel::routing::Router;
use laravel_idempotency::Idempotent;
use serde_json::{Map, Value, json};

async fn store(request: Request) -> laravel::Result<(StatusCode, Json<Value>)> {
    let input: Map<String, Value> = request.parse()?;

    Ok((StatusCode::CREATED, Json(json!({ "id": 1, "item": input["item"] }))))
}

pub fn routes(route: &mut Router) {
    route.post("/orders", store).middleware(Idempotent::new());
}
```

The middleware only handles `POST`, `PUT`, and `PATCH` requests. Other methods pass through unchanged.

The middleware reads the key from the `Idempotency-Key` header, then from the `_idempotency_key` query string, form, or JSON field. If neither carries a key and a key is required, the middleware returns `400 Bad Request`.

When a client sends the same key again with the same request data, the middleware replays the original response with an `Idempotency-Replayed: true` header.

Streams and files are not stored, because their bodies are not in memory. A retry runs the handler again and gets no replay header. See [stored response categories](../getting-started/configuration.md#stored-response-categories) for the responses the middleware skips.

## Request input

Standard HTML forms cannot set custom headers. You may send the key in a hidden input instead, with the `idempotency_field()` view function:

```html
<form method="POST" action="/orders">
    {{ idempotency_field() }}

    <input type="text" name="item">

    <button type="submit">Create order</button>
</form>
```

`idempotency_field()` renders a hidden input named after `IdempotencyConfig::input`, with a new key from `laravel_idempotency::key()`. To use a key generated elsewhere, pass it to the function:

```html
{{ idempotency_field(idempotency_key) }}
```

Handlers may render the same input with `laravel_idempotency::field(None)`, or `field(Some(key))` for an existing key.

Reuse the same key when the form is submitted again. The form fields must also match, and so must each uploaded file's name, type, size, and contents. If they differ, the middleware returns `422 Unprocessable Entity` instead of replaying the stored response. The middleware hashes each file while the framework writes it to disk, so it never holds an upload in memory. See [generating keys](generating-keys.md) for keys created by the application.

If a middleware that runs before `Idempotent` reads a multipart body, the uploaded files are no longer visible to the fingerprint. In that case, only the text fields are compared.

The header takes precedence when both sources carry a key. To read a different field, set `IDEMPOTENCY_INPUT`:

```ini
IDEMPOTENCY_INPUT=_request_key
```

## Route options

Each builder method on `Idempotent` replaces the matching setting for that route. Settings you do not set come from `IdempotencyConfig`:

```rust
use laravel::time::ToSpan;
use laravel_idempotency::{Category, Idempotent, Scope};

route.post("/payments", payments::store).middleware(
    Idempotent::new()
        .ttl(10.minutes())
        .optional()
        .scope(Scope::Ip)
        .header("X-Idempotency-Key")
        .lock_timeout(30.seconds())
        .dont_cache([Category::ClientError]),
);
```

| Method | Replaces |
| --- | --- |
| `ttl` | `IdempotencyConfig::ttl` |
| `required` and `optional` | `IdempotencyConfig::required` |
| `scope` | `IdempotencyConfig::scope` |
| `header` | `IdempotencyConfig::header` |
| `lock_timeout` | `IdempotencyConfig::lock_timeout` |
| `dont_cache` | `IdempotencyConfig::dont_cache` |

The example above stores every response except `4xx` responses, so a failed request leaves the key free for a retry. To store every response on a route even when the configuration skips some categories, pass an empty list:

```rust
Idempotent::new().dont_cache([])
```

The middleware validates the merged settings on every request. A route with an invalid header name or a TTL under one second answers with a server error instead of running the handler.

## Client behavior

Clients must reuse the same key in the header or request input when they retry the same submission. A client that generates a fresh key for every request turns each one into a new operation, and each appears as a separate row in `idempotency:list`.

If a client reuses a key with different request data, the middleware returns `422 Unprocessable Entity`. If a matching request arrives while the first one is still running, the middleware returns `409 Conflict` with `Retry-After: 1`.

The handler and the step that stores its response run in a task of their own. If the client disconnects, the handler still finishes, so the client's retry gets the stored response.

By default the middleware stores error responses like any other, so a key used for a failed attempt cannot be reused with corrected data. Add `Category::ClientError` and `Category::ServerError` to `dont_cache` when clients keep one key per form or operation and must be able to retry after a failure.
