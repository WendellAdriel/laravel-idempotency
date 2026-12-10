import { defineConfig, type DefaultTheme } from 'vitepress'

const configuredBase = process.env.VITEPRESS_BASE ?? '/'
const base = configuredBase.endsWith('/') ? configuredBase : `${configuredBase}/`

const title = 'Idempotency for Laravel'
const description = 'HTTP idempotency middleware for Laravel PHP, Laravel Go, and Laravel Rust'
const image = 'https://laravel-idempotency.wendelladriel.com/banner.png'

/** A framework the package supports, with the docs under its own prefix. */
export interface Framework {
  key: string
  name: string
  package: string
  install: string
  summary: string
  sidebar: DefaultTheme.SidebarItem[]
}

/** Every framework's docs share one page structure under their own prefix. */
function sidebar(key: string): DefaultTheme.SidebarItem[] {
  return [
    { text: 'Overview', link: `/${key}/overview` },
    {
      text: 'Getting Started',
      items: [
        { text: 'Installation', link: `/${key}/getting-started/installation` },
        { text: 'Configuration', link: `/${key}/getting-started/configuration` },
        { text: 'Changelog', link: `/${key}/getting-started/changelog` },
      ],
    },
    {
      text: 'The Basics',
      items: [
        { text: 'Usage', link: `/${key}/basics/usage` },
        { text: 'Scopes', link: `/${key}/basics/scopes` },
        { text: 'Generating Keys', link: `/${key}/basics/generating-keys` },
      ],
    },
    {
      text: 'Operations',
      items: [{ text: 'Maintenance Commands', link: `/${key}/operations/maintenance-commands` }],
    },
  ]
}

const frameworks: Framework[] = [
  {
    key: 'php',
    name: 'Laravel PHP',
    package: 'wendelladriel/laravel-idempotency',
    install: 'composer require wendelladriel/laravel-idempotency',
    summary: 'Middleware and a controller attribute, backed by any cache store with atomic locks.',
    sidebar: sidebar('php'),
  },
  {
    key: 'go',
    name: 'Laravel Go',
    package: 'github.com/WendellAdriel/laravel-idempotency/go',
    install: 'go get github.com/WendellAdriel/laravel-idempotency/go',
    summary: 'A package and an Idempotent middleware struct, with per-route options as fields.',
    sidebar: sidebar('go'),
  },
  {
    key: 'rust',
    name: 'Laravel Rust',
    package: 'laravel-rust-idempotency',
    install: 'cargo add laravel-rust-idempotency',
    summary: 'A service provider and an Idempotent middleware builder, with a typed config section.',
    sidebar: sidebar('rust'),
  },
]

function links(items: DefaultTheme.SidebarItem[]): string[] {
  return items.flatMap((item) => [...(item.link ? [item.link] : []), ...links(item.items ?? [])])
}

export default defineConfig({
  title,
  description,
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
    ['meta', { property: 'og:title', content: title }],
    ['meta', { property: 'og:description', content: description }],
    ['meta', { property: 'og:image', content: image }],
    ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
    ['meta', { name: 'twitter:title', content: title }],
    ['meta', { name: 'twitter:description', content: description }],
    ['meta', { name: 'twitter:image', content: image }],
  ],
  markdown: {
    theme: {
      light: 'github-light-high-contrast',
      dark: 'github-dark-high-contrast',
    },
  },
  themeConfig: {
    logo: '/icon.png',
    frameworks: frameworks.map(({ sidebar, ...framework }) => framework),
    // The picker keeps readers on the same page when they switch frameworks, when it exists there.
    pages: Object.fromEntries(frameworks.map((framework) => [framework.key, links(framework.sidebar)])),
    sidebar: Object.fromEntries(frameworks.map((framework) => [`/${framework.key}/`, framework.sidebar])),
    search: {
      provider: 'local',
      options: {
        // Every framework has a "Usage" page, so results name the framework they belong to.
        _render(src, env, md) {
          const html = md.render(src, env)
          if (env.frontmatter?.search === false) return ''
          const framework = frameworks.find((item) => env.relativePath.startsWith(`${item.key}/`))
          return framework ? html.replace(/<h1([^>]*)>/, `<h1$1>${framework.name}: `) : html
        },
      },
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
