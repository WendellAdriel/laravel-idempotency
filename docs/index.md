---
layout: home

hero:
  name: Idempotency for Laravel
  text: Retry safely. Run once.
  tagline: HTTP idempotency middleware for Laravel PHP, Laravel Go, and Laravel Rust. Send the same request twice with the same key, and your route runs once while the client gets the original response back.
  image:
    src: /hero.webp
    alt: Idempotency for Laravel
  actions:
    - theme: brand
      text: Laravel PHP
      link: /php/overview
    - theme: brand
      text: Laravel Go
      link: /go/overview
    - theme: brand
      text: Laravel Rust
      link: /rust/overview

features:
  - title: One middleware per route
    details: Add the Idempotent middleware to the routes that need safe retries, and change its TTL, scope, header, or stored response categories per route.
  - title: Replays the original response
    details: A retry with the same key and the same request data gets the stored response back, marked with Idempotency-Replayed true.
  - title: Mismatches are rejected
    details: Reusing a key with different request data returns 422 instead of replaying a response that belongs to another request.
  - title: In-flight requests are locked
    details: A matching request that arrives while the first one is still running gets 409 with Retry-After, never a second run.
  - title: Scoped keys
    details: Segment keys by the logged-in user, by IP address, or share them globally across every client.
  - title: Built on Laravel's cache
    details: Responses and locks live in the framework's cache, and the idempotency:list and idempotency:forget commands inspect and clear them.
---
