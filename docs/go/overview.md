<div align="center">
    <img src="/banner.png" alt="Idempotency for Laravel Go" style="width: 520px; max-width: 100%; height: auto; margin-bottom: 2rem;">
</div>

# Idempotency for Laravel Go

- [Introduction](#introduction)
- [When to use Idempotency for Laravel Go](#when-to-use-idempotency-for-laravel-go)
- [How Idempotency for Laravel Go works](#how-idempotency-for-laravel-go-works)
- [Documentation](#documentation)

## Introduction

Idempotency for Laravel Go lets clients retry write requests without doing the same work twice. When a `POST`, `PUT`, or `PATCH` request arrives again with the same idempotency key and the same request data, the `Idempotent` middleware replays the original response instead of running your handler again.

The middleware stores responses and in-flight locks in the application's cache. In multi-server deployments, every server must use the same cache store, such as `database` or `redis`. The `memory` store only suits tests and single-process development.

## When to use Idempotency for Laravel Go

Use Idempotency for Laravel Go on endpoints that clients retry after a timeout, a dropped connection, a double click, a queue retry, or a webhook redelivery. Checkout, payment, order creation, and subscription changes are typical examples, because running them twice creates duplicate side effects.

Idempotency does not replace unique database constraints or domain checks. It works at the HTTP boundary and gives clients a safe retry contract for one request payload and one idempotency key.

## How Idempotency for Laravel Go works

Add the middleware to the routes that change state. The client sends an idempotency key in the configured header, which defaults to `Idempotency-Key`.

```go
import (
	idempotency "github.com/WendellAdriel/laravel-idempotency/go"
	"go.laravel.com/routing"
	"go.laravel.com/web"
)

func API(route *routing.Router) {
	route.Post("/orders", func(r *web.Request) *web.Response {
		return web.Created(map[string]any{"id": 1})
	}).Middleware(idempotency.Idempotent{})
}
```

The first request runs normally, and the middleware stores its response. A later request with the same key, scope, route, method, and payload receives the stored response with an `Idempotency-Replayed: true` header.

If a client reuses the key with different request data, the middleware returns `422 Unprocessable Entity`. If a matching request arrives while the first one is still running, the middleware returns `409 Conflict` with `Retry-After: 1`.

## Documentation

Read the docs in this order if you are adding Idempotency for Laravel Go to an application for the first time:

- [Installation](getting-started/installation.md)
- [Configuration](getting-started/configuration.md)
- [Usage](basics/usage.md)
- [Scopes](basics/scopes.md)
- [Generating keys](basics/generating-keys.md)
- [Maintenance commands](operations/maintenance-commands.md)
