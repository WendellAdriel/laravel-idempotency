<script setup lang="ts">
import { onMounted } from 'vue'
import { withBase } from 'vitepress'

// A page that moved under a framework's prefix. It sends readers to the new page and keeps the anchor.
const props = defineProps<{ to: string }>()
const target = withBase(`${props.to}.html`)

onMounted(() => window.location.replace(target + window.location.hash))
</script>

<template>
  <p>This page moved to <a :href="target">{{ target }}</a>.</p>
</template>
