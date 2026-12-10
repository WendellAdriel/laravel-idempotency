import { h } from 'vue'
import DefaultTheme from 'vitepress/theme'
import Moved from './components/Moved.vue'
import Receipts from './components/Receipts.vue'
import './custom.css'

export default {
  extends: DefaultTheme,
  enhanceApp({ app }) {
    app.component('Moved', Moved)
  },
  Layout: () => h(DefaultTheme.Layout, null, {
    'home-hero-after': () => h(Receipts),
  }),
}
