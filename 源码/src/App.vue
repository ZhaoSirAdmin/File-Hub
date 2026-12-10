<template>
  <div class="app-shell" :data-maximized="maximized ? 'true' : 'false'">
    <div class="edge-grab edge-n" @mousedown.prevent="resize('North')" />
    <div class="edge-grab edge-s" @mousedown.prevent="resize('South')" />
    <div class="edge-grab edge-w" @mousedown.prevent="resize('West')" />
    <div class="edge-grab edge-e" @mousedown.prevent="resize('East')" />
    <div class="edge-grab edge-nw" @mousedown.prevent="resize('NorthWest')" />
    <div class="edge-grab edge-ne" @mousedown.prevent="resize('NorthEast')" />
    <div class="edge-grab edge-sw" @mousedown.prevent="resize('SouthWest')" />
    <div class="edge-grab edge-se" @mousedown.prevent="resize('SouthEast')" />

    <TitleBar :title="`${app.appName} · 局域网文件共享`" />

    <div class="body">
      <SideNav />
      <main class="main">
        <div v-if="bootError" class="state-box">
          <span class="state-title">{{ bootError }}</span>
          <button class="btn btn-sm" @click="boot">重试</button>
        </div>
        <div v-else-if="!app.ready" class="state-box">
          <span class="spinner" />
          <span>正在读取配置…</span>
        </div>
        <template v-else>
          <Overview v-if="nav.page === 'overview'" />
          <Shares v-else-if="nav.page === 'shares'" />
          <SyncPage v-else-if="nav.page === 'sync'" />
          <UsersPage v-else-if="nav.page === 'users'" />
          <Logs v-else-if="nav.page === 'logs'" />
          <SettingsPage v-else-if="nav.page === 'settings'" />
          <About v-else />
        </template>
      </main>
    </div>

    <ToastHost />
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import { api, type ServiceInfo } from './api'
import type { AppErr } from './api/client'
import About from './views/About.vue'
import Logs from './views/Logs.vue'
import Overview from './views/Overview.vue'
import SettingsPage from './views/Settings.vue'
import Shares from './views/Shares.vue'
import SyncPage from './views/Sync.vue'
import UsersPage from './views/Users.vue'
import SideNav from './components/SideNav.vue'
import TitleBar from './components/TitleBar.vue'
import ToastHost from './components/ToastHost.vue'
import { app, applyService, loadBootstrap, nav, refreshStats, toast } from './store/app'

const maximized = ref(false)
const bootError = ref('')
const win = getCurrentWindow()

type ResizeDirection = 'East' | 'North' | 'NorthEast' | 'NorthWest' | 'South' | 'SouthEast' | 'SouthWest' | 'West'
let unlistenResize: UnlistenFn | undefined
let unlistenStatus: UnlistenFn | undefined
let unlistenError: UnlistenFn | undefined
let pollTimer: number | undefined

function resize(direction: ResizeDirection) {
  void win.startResizeDragging(direction).catch(() => undefined)
}

async function boot() {
  bootError.value = ''
  try {
    await loadBootstrap()
  } catch (e) {
    bootError.value = (e as AppErr).message || '初始化失败，请重试'
    toast(bootError.value, 'bad')
  }
}

onMounted(async () => {
  maximized.value = await win.isMaximized().catch(() => false)
  unlistenResize = await win.onResized(async () => {
    maximized.value = await win.isMaximized().catch(() => false)
  })
  unlistenStatus = await listen<ServiceInfo>('server-status', (event) => {
    applyService(event.payload)
    void refreshStats()
  })
  unlistenError = await listen<string>('server-error', (event) => {
    toast(event.payload, 'bad')
  })

  await boot()

  // 网络切换、休眠唤醒或服务意外退出时，界面状态能自动纠正。
  pollTimer = window.setInterval(() => {
    void api
      .serviceInfo()
      .then((info) => applyService(info))
      .catch(() => undefined)
    void refreshStats()
  }, 30000)
})

onUnmounted(() => {
  window.clearInterval(pollTimer)
  unlistenResize?.()
  unlistenStatus?.()
  unlistenError?.()
})
</script>

<style scoped>
.body {
  flex: 1;
  display: flex;
  min-height: 0;
}

.main {
  flex: 1;
  min-width: 0;
  overflow-y: auto;
  padding: 0 var(--pad) 28px;
}
</style>
