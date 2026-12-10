<template>
  <aside class="side">
    <nav class="nav">
      <button
        v-for="item in items"
        :key="item.key"
        class="nav-item"
        :class="{ on: nav.page === item.key }"
        @click="nav.page = item.key"
      >
        <component :is="item.icon" :size="17" :stroke-width="1.8" />
        <span>{{ item.label }}</span>
      </button>
    </nav>

    <div class="side-foot">
      <div class="status">
        <span class="dot" :class="{ live: running }" />
        <span class="status-text">{{ running ? '服务运行中' : '服务已停止' }}</span>
      </div>
      <div class="ver">v{{ app.version || '0.1.0' }}</div>
    </div>
  </aside>
</template>

<script setup lang="ts">
import { computed, type Component } from 'vue'
import { FolderOpen, Info, LayoutDashboard, RefreshCw, ScrollText, Settings, Users } from '@lucide/vue'

import { app, nav } from '../store/app'

const items: { key: string; label: string; icon: Component }[] = [
  { key: 'overview', label: '概览', icon: LayoutDashboard },
  { key: 'shares', label: '共享目录', icon: FolderOpen },
  { key: 'sync', label: '同步文件夹', icon: RefreshCw },
  { key: 'users', label: '用户管理', icon: Users },
  { key: 'logs', label: '访问日志', icon: ScrollText },
  { key: 'settings', label: '设置', icon: Settings },
  { key: 'about', label: '关于', icon: Info },
]

const running = computed(() => app.service?.running ?? false)
</script>

<style scoped>
.side {
  width: var(--side-w);
  flex: none;
  display: flex;
  flex-direction: column;
  background: var(--panel);
  border-right: 1px solid var(--border);
  padding: 12px 10px 14px;
}

.nav {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 10px;
  height: calc(var(--ctl-h) + 4px);
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-ctl);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs);
  text-align: left;
  cursor: pointer;
  transition: background 0.15s, color 0.15s;
}

.nav-item:hover {
  background: var(--card);
  color: var(--text);
}

.nav-item.on {
  background: var(--accent-soft);
  color: var(--text);
}

.nav-item.on :deep(svg) {
  color: var(--accent);
}

.side-foot {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 0 6px;
}

.status {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.dot {
  width: 7px;
  height: 7px;
  flex: none;
  border-radius: var(--radius-pill);
  background: var(--text-dim);
}

.dot.live {
  background: var(--ok);
  box-shadow: 0 0 0 3px var(--ok-soft);
}

.status-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ver {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  font-family: var(--font-mono);
}
</style>
