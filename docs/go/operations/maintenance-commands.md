# Maintenance Commands

- [Introduction](#introduction)
- [Listing stored responses](#listing-stored-responses)
- [Forgetting stored responses](#forgetting-stored-responses)
- [Using the index in code](#using-the-index-in-code)
- [Index bookkeeping](#index-bookkeeping)

## Introduction

Idempotency for Laravel Go registers two console commands that list and remove stored responses. Both read an index that the middleware keeps in the application's cache, next to the responses. Run them against the same cache store as your web servers, such as `database` or `redis`.

## Listing stored responses

Use `idempotency:list` to print a table of the stored responses, newest first:

```shell
go run . idempotency:list
```

Example output:

```text
┌────────┬────────────┬─────────────────┬──────────────┬────────┬────────┬─────────────────────┬────────────┐
│ Scope  ┆ Identifier ┆ Idempotency Key ┆ Route        ┆ Method ┆ Status ┆ Created At          ┆ Expires In │
╞════════╪════════════╪═════════════════╪══════════════╪════════╪════════╪═════════════════════╪════════════╡
│ user   ┆ 5          ┆ checkout-1      ┆ orders.store ┆ POST   ┆ 201    ┆ 2026-12-10 10:12:00 ┆ 59m30s     │
│ ip     ┆ 1.2.3.4    ┆ guest-retry     ┆ /webhooks    ┆ POST   ┆ 200    ┆ 2026-12-10 10:10:15 ┆ 57m45s     │
│ global ┆ -          ┆ reconcile-job   ┆ reports.sync ┆ POST   ┆ 200    ┆ 2026-12-10 10:05:02 ┆ 52m32s     │
└────────┴────────────┴─────────────────┴──────────────┴────────┴────────┴─────────────────────┴────────────┘
Showing 3 of 3 entries.
```

The `Route` column shows the route's name, or its URI when it has no name.

The command accepts filters:

```shell
# every user-scoped row, any identifier
go run . idempotency:list --scope=user

# a single user
go run . idempotency:list --scope=user --id=5

# global entries
go run . idempotency:list --scope=global

# at most 20 rows (50 by default)
go run . idempotency:list --limit=20
```

If you installed the `laravel` CLI, `laravel idempotency:list` runs the same command.

## Forgetting stored responses

Use `idempotency:forget` to remove stored responses, so their keys run again:

```shell
# remove everything (asks for confirmation)
go run . idempotency:forget --all
go run . idempotency:forget --all --force

# remove a single user's responses
go run . idempotency:forget --scope=user --id=5

# remove the responses of an IP address
go run . idempotency:forget --scope=ip --id=1.2.3.4

# remove global-scope responses
go run . idempotency:forget --scope=global

# remove every response stored for a client key, in every scope
go run . idempotency:forget --key=checkout-1
```

Pass exactly one of `--all`, `--scope`, or `--key`. With `--scope=user` or `--scope=ip`, you must also pass `--id`. Only `--all` asks for confirmation, and `--force` skips the question. A usage mistake exits with code `2`.

## Using the index in code

The package's `Manager` exposes the index, so you may build your own tools on it. Reach the `Manager` with `idempotency.From`, which accepts a request or any context from the application:

```go
manager := idempotency.From(ctx)

entries, err := manager.Entries(ctx)
entries, err = manager.EntriesFor(ctx, idempotency.ScopeUser, "5")

removed, err := manager.Forget(ctx, idempotency.ScopeUser, "5")
removed, err = manager.ForgetKey(ctx, "checkout-1")
removed, err = manager.Flush(ctx)
```

Each `Entry` has the `Scope`, `Identifier`, `Key`, `Route`, `Method`, `Status`, `CreatedAt`, and `ExpiresAt` of a stored response. `Identifier` is empty in the global scope. The `Forget`, `ForgetKey`, and `Flush` methods return the number of responses they removed.

## Index bookkeeping

The middleware stores a response before it adds the response to the index. Each scope and identifier has its own index lock, and the commands handle one at a time. Requests for other users keep writing while a command runs.

If an index lock stays busy for five seconds, the middleware skips the index update for that response. The request still succeeds, and retries still replay the stored response, but `idempotency:list` does not show it and `idempotency:forget` cannot remove it. The response expires after its TTL.

A response stored after a command has finished with its scope stays in place. A later run of the command lists or removes it.
