# Usage

- [Route middleware](#route-middleware)
- [Request input](#request-input)
- [Route options](#route-options)
- [Client behavior](#client-behavior)

## Route middleware

Add the `Idempotent` middleware to the routes that create or update data:

```go
import (
	idempotency "github.com/WendellAdriel/laravel-idempotency/go"
	"go.laravel.com/routing"
	"go.laravel.com/web"
)

func API(route *routing.Router) {
	route.Post("/orders", func(r *web.Request) *web.Response {
		input, _ := r.Bind[map[string]any]()

		return web.Created(map[string]any{"id": 1, "item": input["item"]})
	}).Middleware(idempotency.Idempotent{})
}
```

The middleware only handles `POST`, `PUT`, and `PATCH` requests. Other methods pass through unchanged.

The middleware reads the key from the `Idempotency-Key` header, then from the `_idempotency_key` query string, form, or JSON field. If neither carries a key and a key is required, the middleware returns `400 Bad Request`.

When a client sends the same key again with the same request data, the middleware replays the original response with an `Idempotency-Replayed: true` header.

Streams, files, and downloads are not stored, because the middleware cannot buffer their bodies. A retry runs the handler again and gets no replay header. See [stored response categories](../getting-started/configuration.md#stored-response-categories) for the responses the middleware skips.

## Request input

Standard HTML forms cannot set custom headers. You may send the key in a hidden input instead, with the `idempotencyField` view function:

```html
<form method="POST" action="/orders">
	{{idempotencyField}}

	<input type="text" name="item">

	<button type="submit">Create order</button>
</form>
```

`idempotencyField` renders a hidden input named after `Config.Input`, with a new key from `idempotency.Key()`. To use a key generated elsewhere, pass it to the function:

```html
{{idempotencyField .IdempotencyKey}}
```

Handlers may render the same input with `idempotency.From(r).Field()`.

Reuse the same key when the form is submitted again. The form fields must also match, and so must each uploaded file's name, type, size, and contents. If they differ, the middleware returns `422 Unprocessable Entity` instead of replaying the stored response. See [generating keys](generating-keys.md) for keys created by the application.

The header takes precedence when both sources carry a key. To read a different field, set `IDEMPOTENCY_INPUT`:

```ini
IDEMPOTENCY_INPUT=_request_key
```

## Route options

Each field you set on `Idempotent` replaces the matching setting for that route. Fields you leave at their zero value use the package's `Config`:

```go
route.Post("/payments", payments.Store).Middleware(idempotency.Idempotent{
	TTL:            10 * time.Minute,
	KeyRequirement: idempotency.OptionalKey,
	Scope:          idempotency.ScopeIP,
	Header:         "X-Idempotency-Key",
	LockTimeout:    30 * time.Second,
	DontCache:      []idempotency.Category{idempotency.ClientError},
})
```

| Field | Replaces |
| --- | --- |
| `TTL` | `Config.TTL` |
| `KeyRequirement` | `Config.Required` |
| `Scope` | `Config.Scope` |
| `Header` | `Config.Header` |
| `LockTimeout` | `Config.LockTimeout` |
| `DontCache` | `Config.DontCache` |

`KeyRequirement` takes `idempotency.RequireKey` or `idempotency.OptionalKey`. Its zero value, `idempotency.DefaultKey`, follows `Config.Required`.

`DontCache` replaces the configured list when it is not `nil`. The example above stores every response except `4xx` responses, so a failed request leaves the key free for a retry. To store every response on a route even when the configuration skips some categories, pass an empty slice:

```go
idempotency.Idempotent{DontCache: []idempotency.Category{}}
```

The middleware validates the merged settings on every request. A route with a TTL or lock timeout under one second, or with an unknown scope or category, answers with a server error instead of running the handler.

## Client behavior

Clients must reuse the same key in the header or request input when they retry the same submission. A client that generates a fresh key for every request turns each one into a new operation, and each appears as a separate row in `idempotency:list`.

If a client reuses a key with different request data, the middleware returns `422 Unprocessable Entity`. If a matching request arrives while the first one is still running, the middleware returns `409 Conflict` with `Retry-After: 1`.

By default the middleware stores error responses like any other, so a key used for a failed attempt cannot be reused with corrected data. Add `ClientError` and `ServerError` to `DontCache` when clients keep one key per form or operation and must be able to retry after a failure.
