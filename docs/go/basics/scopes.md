# Scopes

- [Introduction](#introduction)
- [User scope](#user-scope)
- [IP scope](#ip-scope)
- [Global scope](#global-scope)
- [Choosing a scope](#choosing-a-scope)

## Introduction

Scopes decide whose requests share idempotency keys. The same key may belong to different users or clients, depending on the scope.

Idempotency for Laravel Go supports three scopes:

| Scope | Constant | Behavior |
| --- | --- | --- |
| `user` | `idempotency.ScopeUser` | Keys belong to the signed-in user. Guest requests fall back to the client IP address. |
| `ip` | `idempotency.ScopeIP` | Keys belong to the client IP address. |
| `global` | `idempotency.ScopeGlobal` | Every client shares keys. |

## User scope

The `user` scope is the default. It keys requests by the ID that `auth.ID` returns for the request, so two users may send the same key without colliding.

A guest request has no user ID, so the middleware keys it by the client IP address and lists it under the `ip` scope.

## IP scope

The `ip` scope keys requests by the client IP address that `r.IP()` returns. Use it for endpoints without authentication that still need to stop duplicate submissions from one client.

Behind a load balancer or proxy, configure Laravel Go's trusted proxies so `r.IP()` returns the client address. Otherwise every client shares the proxy's address and its keys.

## Global scope

The `global` scope shares keys between every user and IP address. Use it only when a key names one operation for everyone, such as a webhook event ID from a trusted provider.

## Choosing a scope

Use `user` for authenticated endpoints, `ip` for guest forms, and `global` for identifiers that a provider guarantees to be unique.

You may set the default scope with `IDEMPOTENCY_SCOPE`, or set it for a single route:

```go
route.Post("/webhooks/payment", webhooks.Payment).Middleware(idempotency.Idempotent{
	Scope: idempotency.ScopeGlobal,
})
```

To read a scope from a string, such as a command flag, use `idempotency.ParseScope`. It returns an error for any value other than `user`, `ip`, or `global`.
