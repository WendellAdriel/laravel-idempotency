import { h } from 'vue'
import DefaultTheme from 'vitepress/theme'
import FrameworkCards from './components/FrameworkCards.vue'
import FrameworkPicker from './components/FrameworkPicker.vue'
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
    'home-features-before': () => h(FrameworkCards),
    'nav-bar-content-before': () => h('div', { class: 'fw-picker-nav' }, [h(FrameworkPicker)]),
    'sidebar-nav-before': () => h('div', { class: 'fw-picker-sidebar' }, [h(FrameworkPicker)]),
  }),
}
