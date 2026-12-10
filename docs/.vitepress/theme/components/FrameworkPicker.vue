<script setup lang="ts">
import { computed } from 'vue'
import { useData, useRoute, withBase } from 'vitepress'

interface Framework {
  key: string
  name: string
}

const { theme, site } = useData()
const route = useRoute()

const frameworks = computed<Framework[]>(() => theme.value.frameworks ?? [])

// The route's path without the base and `.html`, such as `/go/basics/usage`.
const path = computed(() => {
  const withoutBase = route.path.slice(site.value.base.length - 1)
  return withoutBase.replace(/\.html$/, '')
})

const current = computed(() => frameworks.value.find((framework) => path.value.startsWith(`/${framework.key}/`)))

// The same page in another framework's docs, or that framework's overview.
function linkTo(framework: Framework): string {
  const page = current.value ? path.value.replace(`/${current.value.key}/`, `/${framework.key}/`) : ''
  const pages: string[] = theme.value.pages?.[framework.key] ?? []
  const target = pages.includes(page) ? page : `/${framework.key}/overview`

  return withBase(`${target}.html`)
}
</script>

<template>
  <nav v-if="frameworks.length > 1" class="fw-picker" aria-label="Framework">
    <a
      v-for="framework in frameworks"
      :key="framework.key"
      :href="linkTo(framework)"
      class="fw-picker-option"
      :class="{ 'is-active': current?.key === framework.key }"
      :aria-current="current?.key === framework.key ? 'page' : undefined"
    >{{ framework.name.replace('Laravel ', '') }}</a>
  </nav>
</template>

<style scoped>
.fw-picker {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border: 1px solid var(--vp-c-divider);
  border-radius: 8px;
  background: var(--vp-c-bg-soft);
  font-family: var(--vp-font-family-mono);
  font-size: 13px;
  font-weight: 700;
}

.fw-picker-option {
  padding: 3px 12px;
  border-radius: 6px;
  color: var(--vp-c-text-2);
  text-decoration: none;
  transition: color 0.2s, background-color 0.2s;
}

.fw-picker-option:hover {
  color: var(--vp-c-text-1);
}

.fw-picker-option.is-active {
  background: var(--vp-c-brand-1);
  color: var(--vp-c-white);
}
</style>
