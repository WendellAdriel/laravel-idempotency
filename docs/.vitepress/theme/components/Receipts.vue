<script setup lang="ts">
const receipts = [
  {
    title: 'First request',
    outcome: 'Route runs',
    lines: [
      ['POST', '/orders'],
      ['Idempotency-Key', '9f2c-41ab'],
      ['Status', '201 Created'],
    ],
    total: 'Stored for retries',
    replayed: false,
  },
  {
    title: 'Retry, same key',
    outcome: 'Route skipped',
    lines: [
      ['POST', '/orders'],
      ['Idempotency-Key', '9f2c-41ab'],
      ['Status', '201 Created'],
      ['Idempotency-Replayed', 'true'],
    ],
    total: 'Original response',
    replayed: true,
  },
]
</script>

<template>
  <section class="rc-receipts" aria-label="A request and its retry with the same idempotency key">
    <p class="rc-receipts-label">Same key, one charge</p>
    <div class="rc-receipts-row">
      <article v-for="receipt in receipts" :key="receipt.title" class="rc-receipt" :class="{ 'is-replayed': receipt.replayed }">
        <header>
          <span>{{ receipt.title }}</span>
          <strong>{{ receipt.outcome }}</strong>
        </header>
        <dl>
          <div v-for="[name, value] in receipt.lines" :key="name">
            <dt>{{ name }}</dt>
            <dd>{{ value }}</dd>
          </div>
        </dl>
        <footer>{{ receipt.total }}</footer>
      </article>
    </div>
  </section>
</template>
