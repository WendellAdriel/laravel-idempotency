<script setup lang="ts">
import { computed } from 'vue'
import { useData, withBase } from 'vitepress'

interface Framework {
  key: string
  name: string
  install: string
  summary: string
}

const { theme } = useData()
const frameworks = computed<Framework[]>(() => theme.value.frameworks ?? [])
</script>

<template>
  <section class="fw-cards" aria-label="Choose your framework">
    <p class="fw-cards-label">Choose your framework</p>
    <div class="fw-cards-row">
      <a v-for="framework in frameworks" :key="framework.key" class="fw-card" :href="withBase(`/${framework.key}/overview.html`)">
        <h2>{{ framework.name }}</h2>
        <p>{{ framework.summary }}</p>
        <code>{{ framework.install }}</code>
        <span class="fw-card-link">Read the docs →</span>
      </a>
    </div>
  </section>
</template>

<style scoped>
.fw-cards {
  margin: 0 auto 48px;
  padding: 0 24px;
  max-width: 1152px;
}

@media (min-width: 640px) {
  .fw-cards {
    padding: 0 48px;
  }
}

@media (min-width: 960px) {
  .fw-cards {
    padding: 0 64px;
  }
}

.fw-cards-label {
  margin-bottom: 16px;
  font-family: var(--vp-font-family-mono);
  font-size: 13px;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--vp-c-text-2);
}

.fw-cards-row {
  display: grid;
  gap: 16px;
  grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
}

.fw-card {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 24px;
  border: 1px solid var(--vp-c-divider);
  border-radius: 12px;
  background: var(--vp-c-bg-soft);
  color: var(--vp-c-text-1);
  text-decoration: none;
  transition: border-color 0.2s;
}

.fw-card:hover {
  border-color: var(--vp-c-brand-1);
}

.fw-card h2 {
  margin: 0;
  border: 0;
  padding: 0;
  font-size: 20px;
  line-height: 28px;
}

.fw-card p {
  margin: 0;
  flex-grow: 1;
  font-size: 14px;
  line-height: 22px;
  color: var(--vp-c-text-2);
}

.fw-card code {
  padding: 8px 12px;
  border-radius: 6px;
  background: var(--vp-c-bg);
  font-size: 12px;
  /* Long module paths wrap at their slashes instead of hiding behind a scrollbar. */
  overflow-wrap: anywhere;
}

.fw-card-link {
  font-size: 14px;
  font-weight: 600;
  color: var(--vp-c-brand-1);
}
</style>
