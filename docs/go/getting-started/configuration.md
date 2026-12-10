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

Idempotency for Laravel Go reads its settings from environment variables when the application starts. Every variable is optional:

```ini
IDEMPOTENCY_TTL=3600
IDEMPOTENCY_REQUIRED=true
IDEMPOTENCY_SCOPE=user
IDEMPOTENCY_HEADER=Idempotency-Key
IDEMPOTENCY_INPUT=_idempotency_key
IDEMPOTENCY_LOCK_TIMEOUT=10
```

The values above are the defaults. The application refuses to start when a value is invalid, and the error names the variable to fix.

## Changing settings in code

Each function you pass to `idempotency.New` receives the `Config` after the environment is read, so it may change any field:

```go
idempotency.New(func(cfg *idempotency.Config) {
	cfg.TTL = 24 * time.Hour
	cfg.DontCache = []idempotency.Category{idempotency.ServerError}
})
```

The package validates the result as well, so a function that sets `TTL` to zero also stops the application from starting.

## Time to live

`TTL` defines how long a stored response is replayed. `IDEMPOTENCY_TTL` sets it in seconds:

```ini
IDEMPOTENCY_TTL=3600
```

Use a value long enough for the retry window your clients need. After the TTL expires, the same key starts a new request. The TTL must be at least one second.

## Required key

`Required` decides whether protected requests must carry a key in the configured header or request input:

```ini
IDEMPOTENCY_REQUIRED=true
```

When it is on, a request without a key gets `400 Bad Request`. When it is off, requests without a key run as usual and nothing is stored.

## Scope

`Scope` decides whose requests share keys:

```ini
IDEMPOTENCY_SCOPE=user
```

Supported values are `user`, `ip`, and `global`. See [scopes](../basics/scopes.md) for the behavior of each one.

## Header name

`Header` is the request header that carries the key:

```ini
IDEMPOTENCY_HEADER=Idempotency-Key
```

If your client sends `X-Idempotency-Key`, set `IDEMPOTENCY_HEADER=X-Idempotency-Key`, or set the header on a single route.

## Request input name

`Input` is the query string, form, or JSON field the middleware reads when the header is missing:

```ini
IDEMPOTENCY_INPUT=_idempotency_key
```

The default matches the hidden input that the `idempotencyField` view function renders. The header takes precedence when both carry a key.

## Stored response categories

`DontCache` lists the response categories the middleware does not store. It is empty by default, so every response is stored. Each category covers one status range:

| Category | Constant | Status codes |
| --- | --- | --- |
| `informational` | `idempotency.Informational` | `1xx` |
| `success` | `idempotency.Success` | `2xx` |
| `redirection` | `idempotency.Redirection` | `3xx` |
| `client_error` | `idempotency.ClientError` | `4xx` |
| `server_error` | `idempotency.ServerError` | `5xx` |

When a response's category is in `DontCache`, the middleware leaves the key untouched. The client may retry with the same key, and the handler runs again. The [maintenance index](../operations/maintenance-commands.md) does not list responses that were not stored.

A request that fails validation otherwise holds its key for the whole TTL. Sending the corrected payload with the same key returns `422 Unprocessable Entity`, because the request data no longer matches, even though the operation never happened. Skip `ClientError` to free the key for those retries:

```go
idempotency.New(func(cfg *idempotency.Config) {
	cfg.DontCache = []idempotency.Category{idempotency.ClientError, idempotency.ServerError}
})
```

There is no environment variable for `DontCache`. Set it in code, or per route with the middleware's `DontCache` field.

The middleware only stores buffered responses. Streams, files, and downloads run again on every retry and carry no `Idempotency-Replayed` header, whatever their category. So does any response without a body, except a `1xx`, `204`, or `3xx` response. Do not rely on the middleware to prevent repeated side effects on endpoints that return these responses.

## Lock timeout

`LockTimeout` is how long a request holds its key while the handler runs. `IDEMPOTENCY_LOCK_TIMEOUT` sets it in seconds:

```ini
IDEMPOTENCY_LOCK_TIMEOUT=10
```

Increase it for endpoints with long processing times. If the lock expires before the handler finishes, a matching request may run concurrently. The lock timeout must be at least one second.
