<template>
  <div class="path-input" :class="{ hot: dragging, bad: !!error }">
    <div class="row">
      <input
        :value="modelValue"
        readonly
        :placeholder="placeholder || '把文件夹拖进来，或点右侧「选择…」'"
        @click="pick"
      />
      <button v-if="modelValue" class="icon-btn" type="button" title="清空" @click.stop="clear">
        <X :size="14" />
      </button>
      <button class="btn btn-sm" type="button" @click.stop="pick">选择…</button>
    </div>
    <span v-if="error" class="err-text">{{ error }}</span>
    <span v-else-if="dragging" class="hint">松开即可使用这个文件夹</span>
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { open } from '@tauri-apps/plugin-dialog'
import { X } from '@lucide/vue'

import { api } from '../api'
import type { AppErr } from '../api/client'

const props = defineProps<{
  modelValue: string
  kind?: 'dir' | 'file'
  placeholder?: string
}>()

const emit = defineEmits<{ 'update:modelValue': [string] }>()

const dragging = ref(false)
const error = ref('')
let unlisten: (() => void) | undefined

async function accept(path: string) {
  if (!path) return
  try {
    const result = await api.checkPath(path)
    if (!result.exists) {
      error.value = '路径不存在'
      return
    }
    const kind = props.kind ?? 'dir'
    if (kind === 'dir' && !result.isDir) {
      error.value = '这里要选文件夹'
      return
    }
    if (kind === 'file' && result.isDir) {
      error.value = '这里要选文件'
      return
    }
    error.value = ''
    emit('update:modelValue', path)
  } catch (e) {
    error.value = (e as AppErr).message
  }
}

function clear() {
  error.value = ''
  emit('update:modelValue', '')
}

async function pick() {
  try {
    const path = await open({ multiple: false, directory: (props.kind ?? 'dir') === 'dir' })
    if (typeof path === 'string') void accept(path)
  } catch (e) {
    error.value = (e as AppErr).message || '无法打开选择窗口'
  }
}

onMounted(async () => {
  unlisten = await getCurrentWebview().onDragDropEvent((event) => {
    const payload = event.payload
    if (payload.type === 'enter' || payload.type === 'over') {
      dragging.value = true
      return
    }
    if (payload.type === 'leave') {
      dragging.value = false
      return
    }
    if (payload.type === 'drop') {
      dragging.value = false
      const paths = payload.paths ?? []
      if (!paths.length) return
      if (paths.length > 1) error.value = `已忽略其余 ${paths.length - 1} 个`
      void accept(paths[0])
    }
  })
})

onUnmounted(() => unlisten?.())

defineExpose({ accept })
</script>

<style scoped>
.path-input {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.row {
  display: flex;
  align-items: center;
  gap: 6px;
}

input {
  flex: 1;
  min-width: 0;
  height: var(--ctl-h);
  padding: 0 10px;
  background: var(--field);
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  color: var(--text);
  outline: none;
  cursor: pointer;
  font-size: var(--fs-sm);
}

input::placeholder {
  color: var(--text-dim);
}

.hot input {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.bad input {
  border-color: var(--danger);
}
</style>
