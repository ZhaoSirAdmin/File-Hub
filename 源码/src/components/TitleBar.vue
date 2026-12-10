<template>
  <header class="titlebar" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <span class="mark" data-tauri-drag-region>传</span>
      <span class="title" data-tauri-drag-region>{{ title }}</span>
    </div>
    <div class="btns">
      <button class="win-btn" type="button" title="最小化" aria-label="最小化" @click="win.minimize()">
        <Minus :size="15" :stroke-width="1.8" />
      </button>
      <button class="win-btn" type="button" title="最大化" aria-label="最大化" @click="win.toggleMaximize()">
        <Square :size="12" :stroke-width="1.8" />
      </button>
      <button class="win-btn close" type="button" title="关闭" aria-label="关闭" @click="win.close()">
        <X :size="15" :stroke-width="1.8" />
      </button>
    </div>
  </header>
</template>

<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Minus, Square, X } from '@lucide/vue'

defineProps<{ title: string }>()

const win = getCurrentWindow()
</script>

<style scoped>
.titlebar {
  height: 40px;
  flex: none;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 8px 0 12px;
  background: var(--panel);
  border-bottom: 1px solid var(--border);
  user-select: none;
}

.brand {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
}

.mark {
  width: 22px;
  height: 22px;
  flex: none;
  border-radius: var(--radius-sm);
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 700;
  display: flex;
  align-items: center;
  justify-content: center;
}

.title {
  font-size: var(--fs-sm);
  color: var(--text-sub);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.btns {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: none;
}

.win-btn {
  width: 34px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-sub);
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: background 0.15s, color 0.15s;
}

.win-btn:hover {
  background: var(--card-hi);
  color: var(--text);
}

.win-btn.close:hover {
  background: var(--danger-soft);
  color: var(--danger);
}
</style>
