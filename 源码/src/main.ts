import { createApp } from 'vue'

import App from './App.vue'
import { api } from './api'
import { applyDensity } from './lib/density'
import { fitWindowToScreen, restoreOrFit } from './lib/fit-window'
import './styles/theme.css'
import './styles/base.css'
import './styles/controls.css'

window.addEventListener('error', (event) => {
  void api
    .logFrontend(`error: ${event.message} @ ${event.filename}:${event.lineno}`)
    .catch(() => undefined)
})
window.addEventListener('unhandledrejection', (event) => {
  const reason =
    event.reason instanceof Error
      ? `${event.reason.message} ${event.reason.stack ?? ''}`
      : String(event.reason)
  void api.logFrontend(`unhandledrejection: ${reason}`).catch(() => undefined)
})

applyDensity()
performance.mark('app-start')

createApp(App).mount('#app')

requestAnimationFrame(async () => {
  try {
    const saved = await api.loadWindowState()
    await restoreOrFit(saved)
  } catch {
    await fitWindowToScreen()
  }
})
