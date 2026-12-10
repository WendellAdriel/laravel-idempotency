---
layout: home

hero:
  name: Idempotency for Laravel PHP
  text: Retry safely. Run once.
  tagline: HTTP idempotency middleware for Laravel. Send the same request twice with the same key, and your route runs once while the client gets the original response back.
  image:
    src: /hero.webp
    alt: Idempotency for Laravel PHP
  actions:
    - theme: brand
      text: Get started
      link: /php/getting-started/installation
    - theme: alt
      text: Overview
      link: /php/overview
    - theme: alt
      text: Usage
      link: /php/basics/usage

features:
  - title: Middleware or attribute
    details: Add the Idempotent middleware to a route, or put the Idempotent attribute on a controller or one of its methods. Both take the same options.
  - title: Replays the original response
    details: A retry with the same key and the same request data gets the stored response back, marked with Idempotency-Replayed true.
  - title: Mismatches are rejected
    details: Reusing a key with different request data returns 422 instead of replaying a response that belongs to another request.
  - title: In-flight requests are locked
    details: A matching request that arrives while the first one is still running gets 409 with Retry-After, never a second run.
  - title: Scoped keys
    details: Segment keys by authenticated user, by IP address, or share them globally across every client.
  - title: Built on Laravel's cache
    details: Responses and locks live in any cache store with atomic locks, and idempotency:list and idempotency:forget inspect and clear them.
---
