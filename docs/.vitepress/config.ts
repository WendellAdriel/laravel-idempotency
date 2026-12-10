import { defineConfig } from 'vitepress'

const configuredBase = process.env.VITEPRESS_BASE ?? '/'
const base = configuredBase.endsWith('/') ? configuredBase : `${configuredBase}/`

export default defineConfig({
  title: 'Idempotency for Laravel PHP',
  description: 'HTTP idempotency middleware for Laravel applications',
  base,
  head: [
    ['link', { rel: 'icon', href: `${base}favicon.ico`, sizes: '48x48' }],
    ['link', { rel: 'icon', type: 'image/png', href: `${base}favicon-32x32.png`, sizes: '32x32' }],
    ['link', { rel: 'apple-touch-icon', href: `${base}apple-touch-icon.png` }],
    ['meta', { name: 'theme-color', content: '#d60000' }],
    ['link', { rel: 'preconnect', href: 'https://fonts.googleapis.com' }],
    ['link', { rel: 'preconnect', href: 'https://fonts.gstatic.com', crossorigin: '' }],
    ['link', { rel: 'stylesheet', href: 'https://fonts.googleapis.com/css2?family=DM+Sans:opsz,wght@9..40,400..700&family=Space+Mono:wght@400;700&display=swap' }],
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:title', content: 'Idempotency for Laravel PHP' }],
    ['meta', { property: 'og:description', content: 'HTTP idempotency middleware for Laravel applications' }],
    ['meta', { property: 'og:image', content: 'https://laravel-idempotency.wendelladriel.com/banner.png' }],
    ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
    ['meta', { name: 'twitter:title', content: 'Idempotency for Laravel PHP' }],
    ['meta', { name: 'twitter:description', content: 'HTTP idempotency middleware for Laravel applications' }],
    ['meta', { name: 'twitter:image', content: 'https://laravel-idempotency.wendelladriel.com/banner.png' }],
  ],
  markdown: {
    theme: {
      light: 'github-light-high-contrast',
      dark: 'github-dark-high-contrast',
    },
  },
  themeConfig: {
    logo: '/icon.png',
    nav: [
      { text: 'Guide', link: '/getting-started/installation' },
      { text: 'Usage', link: '/basics/usage' },
      { text: 'Scopes', link: '/basics/scopes' },
    ],
    sidebar: [
      { text: 'Overview', link: '/overview' },
      {
        text: 'Getting Started',
        items: [
          { text: 'Installation', link: '/getting-started/installation' },
          { text: 'Configuration', link: '/getting-started/configuration' },
          { text: 'Changelog', link: '/getting-started/changelog' },
        ],
      },
      {
        text: 'The Basics',
        items: [
          { text: 'Usage', link: '/basics/usage' },
          { text: 'Scopes', link: '/basics/scopes' },
          { text: 'Generating Keys', link: '/basics/generating-keys' },
        ],
      },
      {
        text: 'Operations',
        items: [
          { text: 'Maintenance Commands', link: '/operations/maintenance-commands' },
        ],
      },
    ],
    search: {
      provider: 'local',
    },
    socialLinks: [
      { icon: 'github', link: 'https://github.com/wendelladriel/laravel-idempotency' },
    ],
    editLink: {
      pattern: 'https://github.com/wendelladriel/laravel-idempotency/edit/main/docs/:path',
      text: 'Edit this page on GitHub',
    },
  },
})
