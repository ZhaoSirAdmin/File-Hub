import { reactive } from 'vue'

import { api, type ServiceInfo, type Settings, type Stats } from '../api'

export const app = reactive({
  ready: false,
  appName: '传输助手',
  version: '',
  dataDir: '',
  settings: null as Settings | null,
  service: null as ServiceInfo | null,
  stats: null as Stats | null,
})

export const nav = reactive({ page: 'overview' })

export type ToastKind = 'ok' | 'bad' | 'info'
export interface ToastItem {
  id: number
  text: string
  kind: ToastKind
}

export const toasts = reactive<ToastItem[]>([])
let toastSeq = 0

export function toast(text: string, kind: ToastKind = 'info') {
  const id = ++toastSeq
  toasts.push({ id, text, kind })
  window.setTimeout(() => {
    const index = toasts.findIndex((t) => t.id === id)
    if (index >= 0) toasts.splice(index, 1)
  }, 3000)
}

export async function loadBootstrap() {
  const data = await api.bootstrap()
  app.appName = data.appName
  app.version = data.version
  app.dataDir = data.dataDir
  app.settings = data.settings
  app.service = data.service
  app.ready = true
  void refreshStats()
}

export async function refreshStats() {
  try {
    app.stats = await api.stats()
  } catch {
    app.stats = null
  }
}

export function applyService(info: ServiceInfo) {
  app.service = info
}
