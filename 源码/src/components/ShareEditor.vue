<template>
  <Modal :open="open" :title="share ? '编辑共享' : '新增共享'" @close="$emit('close')">
    <div class="field">
      <label>共享名称</label>
      <input v-model="form.name" class="input" maxlength="40" placeholder="例如：项目资料" @input="nameTouched = true" />
    </div>

    <div class="field">
      <label>文件夹路径</label>
      <PathInput v-model="form.path" kind="dir" />
    </div>

    <div class="field">
      <label>权限</label>
      <div class="segmented">
        <button type="button" :class="{ on: !form.writable }" @click="form.writable = false">只读</button>
        <button type="button" :class="{ on: form.writable }" @click="form.writable = true">可写</button>
      </div>
      <span class="hint">只读：浏览、下载；可写：还能上传、新建、重命名、删除（删除进回收站）。</span>
    </div>

    <div class="field row-field">
      <label>需要访问密码</label>
      <Toggle v-model="requirePassword" />
    </div>

    <div v-if="requirePassword" class="field">
      <label>访问密码</label>
      <div class="pw-row">
        <input
          v-model="form.password"
          class="input"
          :type="showPassword ? 'text' : 'password'"
          placeholder="设置一个访问密码"
          autocomplete="new-password"
        />
        <button class="btn btn-sm" type="button" @click="showPassword = !showPassword">
          {{ showPassword ? '隐藏' : '显示' }}
        </button>
      </div>
      <span class="hint">密码保存在本机配置文件里，只用于挡住同一局域网内的其他人。</span>
    </div>
    <p v-else class="hint password-off">
      这个共享不需要密码，同一局域网内谁打开都能访问。以后想加密码，随时回来打开上面的开关。
    </p>

    <div class="field row-field">
      <label>启用这个共享</label>
      <Toggle v-model="form.enabled" />
    </div>

    <p v-if="error" class="err-text">{{ error }}</p>

    <template #foot>
      <button class="btn" type="button" @click="$emit('close')">取消</button>
      <button class="btn btn-primary" type="button" @click="submit">保存</button>
    </template>
  </Modal>
</template>

<script setup lang="ts">
import { reactive, ref, watch } from 'vue'

import { api, type Share } from '../api'
import type { AppErr } from '../api/client'
import { baseName } from '../lib/format'
import Modal from './Modal.vue'
import PathInput from './PathInput.vue'
import Toggle from './Toggle.vue'

const props = defineProps<{ open: boolean; share: Share | null }>()
const emit = defineEmits<{ close: []; save: [Share] }>()

const form = reactive({
  name: '',
  path: '',
  writable: false,
  password: '',
  enabled: true,
})
const error = ref('')
const showPassword = ref(false)
const requirePassword = ref(false)
let nameTouched = false

watch(requirePassword, (enabled) => {
  if (!enabled) form.password = ''
})

watch(
  () => props.open,
  (open) => {
    if (!open) return
    const source = props.share
    form.name = source?.name ?? ''
    form.path = source?.path ?? ''
    form.writable = source?.writable ?? false
    form.password = source?.password ?? ''
    form.enabled = source?.enabled ?? true
    requirePassword.value = !!source?.password
    error.value = ''
    showPassword.value = false
    nameTouched = !!source
  },
  { immediate: true },
)

watch(
  () => form.path,
  (path) => {
    if (!nameTouched && path) {
      form.name = baseName(path)
    }
  },
)

function newId() {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID()
  return 's' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8)
}

async function submit() {
  error.value = ''
  const name = form.name.trim()
  const path = form.path.trim()
  if (!name) {
    error.value = '请填写共享名称'
    return
  }
  if (!path) {
    error.value = '请选择要共享的文件夹'
    return
  }
  if (requirePassword.value && !form.password) {
    error.value = '请设置密码，或关闭「需要访问密码」'
    return
  }
  try {
    const check = await api.checkPath(path)
    if (!check.exists || !check.isDir) {
      error.value = '这个文件夹不存在，或路径不是文件夹'
      return
    }
  } catch (e) {
    error.value = (e as AppErr).message
    return
  }
  emit('save', {
    id: props.share?.id ?? newId(),
    name,
    path,
    writable: form.writable,
    password: requirePassword.value ? form.password : '',
    enabled: form.enabled,
  })
}
</script>

<style scoped>
.pw-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.row-field {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
}

.row-field label {
  color: var(--text);
  font-size: var(--fs);
}

.password-off {
  margin: -4px 0 14px;
  line-height: 1.6;
}
</style>
