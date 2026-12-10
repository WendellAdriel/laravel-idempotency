# Generating Keys

- [Introduction](#introduction)
- [Application-generated keys](#application-generated-keys)
- [Client-generated keys](#client-generated-keys)

## Introduction

An idempotency key names a retryable operation. Every retry of an operation uses the same key, and every new operation uses a new key.

## Application-generated keys

To generate a key in your application code, call `laravel_idempotency::key`:

```rust
let key = laravel_idempotency::key();
```

`key` returns a random 64-character string from `laravel::str::random`.

## Client-generated keys

Most HTTP clients generate a key and keep it before they send the first request. If the request times out, or the client cannot tell whether the server finished the operation, the client retries with the same key and the same payload.

Do not generate a new key for each retry. A new key tells Idempotency for Laravel Rust that the request is a different operation.
