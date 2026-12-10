# Installation

- [Requirements](#requirements)
- [Installing Idempotency for Laravel Go](#installing-idempotency-for-laravel-go)
- [Registering the package](#registering-the-package)
- [Next steps](#next-steps)

## Requirements

Idempotency for Laravel Go requires Go 1.27 or higher and Laravel Go `v0.3`.

## Installing Idempotency for Laravel Go

You may add Idempotency for Laravel Go to a Laravel Go application with `go get`:

```shell
go get github.com/WendellAdriel/laravel-idempotency/go
```

The module lives in the `go` directory of the repository, so its releases are tagged `go/vX.Y.Z`.

## Registering the package

Add the package to `Packages` in `bootstrap/app.go`:

```go
import (
	laravel "go.laravel.com"

	idempotency "github.com/WendellAdriel/laravel-idempotency/go"
)

func Options() laravel.Options {
	return laravel.Options{
		Packages: []laravel.Package{idempotency.New()},
		// ...
	}
}
```

When the application starts, the package reads its settings from the environment and registers three things:

- the `idempotency:list` and `idempotency:forget` console commands
- the `idempotencyField` view function for forms
- the package's `Manager`, which handlers and commands reach with `idempotency.From(ctx)`

If a setting is invalid, such as `IDEMPOTENCY_TTL=0`, the application refuses to start and names the variable to fix.

## Next steps

After installation, review the [configuration options](configuration.md), choose a [scope](../basics/scopes.md), and add the `Idempotent` middleware to the routes that need safe retries.
