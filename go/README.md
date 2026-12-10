<div align="center">
    <img src="https://github.com/wendelladriel/laravel-idempotency/raw/main/docs/public/icon.png" alt="Idempotency for Laravel Go" height="160"/>
    <p>
        <h1>Idempotency for Laravel Go</h1>
        HTTP idempotency middleware for Laravel Go applications
    </p>
</div>

<p align="center">
    <a href="https://pkg.go.dev/github.com/WendellAdriel/laravel-idempotency/go"><img src="https://pkg.go.dev/badge/github.com/WendellAdriel/laravel-idempotency/go.svg" alt="Go Reference"></a>
    <a href="https://github.com/wendelladriel/laravel-idempotency/actions/workflows/go.yml"><img alt="Go workflow status" src="https://img.shields.io/github/actions/workflow/status/wendelladriel/laravel-idempotency/go.yml?branch=main&label=Go&style=flat-square"></a>
    <a href="https://laravel-idempotency.wendelladriel.com/go/overview"><img src="https://img.shields.io/badge/docs-website-blue?logo=readthedocs&style=flat-square" alt="Documentation"></a>
</p>

## Installation

Add the module to a Laravel Go application:

```shell
go get github.com/WendellAdriel/laravel-idempotency/go
```

Register the package in `bootstrap/app.go`:

```go
laravel.Options{
	Packages: []laravel.Package{idempotency.New()},
}
```

## Usage

Add the `Idempotent` middleware to the routes that create or update data:

```go
route.Post("/orders", orders.Store).Middleware(idempotency.Idempotent{})
```

A retry with the same `Idempotency-Key` header and the same payload gets the stored response back with `Idempotency-Replayed: true`. A reused key with another payload gets `422`, a missing key gets `400`, and a retry while the first request still runs gets `409` with `Retry-After`.

Set fields on the struct to change one route:

```go
route.Post("/payments", payments.Store).Middleware(idempotency.Idempotent{
	TTL:       24 * time.Hour,
	Scope:     idempotency.ScopeIP,
	DontCache: []idempotency.Category{idempotency.ServerError},
})
```

Forms send the key in a hidden input that the `idempotencyField` view function renders. The `idempotency:list` and `idempotency:forget` commands list and remove stored responses.

Read the full documentation at [laravel-idempotency.wendelladriel.com/go](https://laravel-idempotency.wendelladriel.com/go/overview).

## Releases

Releases are tagged `go/vX.Y.Z`, because the module lives in the `go` directory of this repository.

## License

Idempotency for Laravel Go is open-sourced software licensed under the [MIT license](LICENSE.md).
