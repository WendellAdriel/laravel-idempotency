<div align="center">
    <img src="/banner.png" alt="Idempotency for Laravel PHP" style="width: 520px; max-width: 100%; height: auto; margin-bottom: 2rem;">
</div>

# Idempotency for Laravel PHP

- [Introduction](#introduction)
- [When to use Idempotency for Laravel PHP](#when-to-use-idempotency-for-laravel-php)
- [How Idempotency for Laravel PHP works](#how-idempotency-for-laravel-php-works)
- [Documentation](#documentation)

## Introduction

Idempotency for Laravel PHP helps you safely retry write-oriented HTTP requests without performing the same work twice. When a `POST`, `PUT`, or `PATCH` request is sent again with the same idempotency key and the same request data, the package replays the original response instead of executing your route again.

The HTTP middleware stores responses and acquires in-flight locks through Laravel's cache system. Use a cache driver that supports atomic locks. In multi-server deployments, every application server must use the same shared cache backend. The `array` driver is only suitable for tests or single-process development. See Laravel's [atomic lock documentation](https://laravel.com/docs/cache#atomic-locks) for supported deployment options.

## When to use Idempotency for Laravel PHP

Use Idempotency for Laravel PHP on endpoints where clients may retry a request after a timeout, network interruption, double-click, queue retry, or webhook redelivery. It is especially useful for checkout, payment, order creation, subscription changes, and other operations where executing the same request twice would create duplicate side effects.

Idempotency is not a replacement for unique database constraints or domain-level guards. It sits at the HTTP boundary and gives clients a safe retry contract for a specific request payload and idempotency key.

## How Idempotency for Laravel PHP works

Attach the middleware or attribute to routes that mutate state. The client sends an idempotency key in the configured header, which defaults to `Idempotency-Key`.

```php
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Route;
use WendellAdriel\Idempotency\Http\Middleware\Idempotent;

Route::post('/orders', function (Request $request) {
    return response()->json([
        'id' => 1,
        'item' => $request->input('item'),
    ], 201);
})->middleware(Idempotent::class);
```

The first request runs normally. The package stores the response when its status category is enabled and its content can be captured safely. A later request with the same key, scope, route, method, and payload receives the stored response with an `Idempotency-Replayed: true` header.

If the same key is reused with different request data, the package returns `422 Unprocessable Entity`. If a matching request arrives while the first request is still running, the package returns `409 Conflict` with `Retry-After: 1`.

## Documentation

Read the docs in this order if you are adding Idempotency for Laravel PHP to an application for the first time:

- [Installation](getting-started/installation.md)
- [Configuration](getting-started/configuration.md)
- [Usage](basics/usage.md)
- [Scopes](basics/scopes.md)
- [Generating keys](basics/generating-keys.md)
- [Maintenance commands](operations/maintenance-commands.md)
