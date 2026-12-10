<template>
  <Modal :open="open" :title="user ? '编辑账号' : '新增账号'" @close="$emit('close')">
    <div class="field">
      <label>显示名称</label>
      <input v-model="form.name" class="input" maxlength="24" placeholder="例如：财务小王" />
      <span class="hint">只在这里和访问日志里显示，登录用的是下面的用户名。</span>
    </div>

    <div class="field">
      <label>登录用户名</label>
      <input v-model="form.username" class="input" maxlength="32" autocomplete="off" placeholder="例如：wangcai" />
      <span class="hint">不区分大小写，不能有空格。</span>
    </div>

    <div class="field">
      <label>密码</label>
      <div class="pw-row">
        <input
          v-model="form.password"
          class="input"
          :type="showPassword ? 'text' : 'password'"
          :placeholder="user ? '留空表示不修改密码' : '设置一个登录密码'"
          autocomplete="new-password"
        />
        <button class="btn btn-sm" type="button" @click="showPassword = !showPassword">
          {{ showPassword ? '隐藏' : '显示' }}
        </button>
      </div>
      <span class="hint">密码不会明文保存在配置文件里，只存加盐哈希，忘了只能重设。</span>
    </div>

    <div class="field">
      <label>能访问的共享目录</label>
      <div v-if="shares.length" class="picks">
        <label v-for="item in shares" :key="item.id" class="pick" :class="{ on: form.shareIds.includes(item.id) }">
          <input v-model="form.shareIds" type="checkbox" :value="item.id" />
          <span class="pick-name">{{ item.name }}</span>
          <span class="chip" :class="item.writable ? 'chip-ok' : 'chip-warn'">
            {{ item.writable ? '可写' : '只读' }}
          </span>
        </label>
      </div>
      <span v-else class="hint">还没有共享目录，先去「共享目录」里添加，再回来分配权限。</span>
      <span class="hint">勾选的目录会出现在这个账号的网页端首页，没勾的完全看不到。</span>
    </div>

    <div class="field row-field">
      <label>启用这个账号</label>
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

import type { AccessUser, Share } from '../api'
import Modal from './Modal.vue'
import Toggle from './Toggle.vue'

const props = defineProps<{
  open: boolean
  user: AccessUser | null
  shares: Share[]
  /** 已被其它账号占用的用户名（小写） */
  taken: string[]
}>()
const emit = defineEmits<{ close: []; save: [AccessUser] }>()

const form = reactive({
  name: '',
  username: '',
  password: '',
  shareIds: [] as string[],
  enabled: true,
})
const error = ref('')
const showPassword = ref(false)

watch(
  () => props.open,
  (open) => {
    if (!open) return
    const source = props.user
    form.name = source?.name ?? ''
    form.username = source?.username ?? ''
    form.password = ''
    form.shareIds = source ? source.shareIds.slice() : []
    form.enabled = source?.enabled ?? true
    error.value = ''
    showPassword.value = false
  },
  { immediate: true },
)

function newId() {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID()
  return 'u' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8)
}

function submit() {
  error.value = ''
  const username = form.username.trim()
  const name = form.name.trim() || username
  if (!username) {
    error.value = '请填写登录用户名'
    return
  }
  if (/\s/.test(username)) {
    error.value = '用户名不能包含空格'
    return
  }
  if (props.taken.includes(username.toLowerCase())) {
    error.value = '这个用户名已经被占用了'
    return
  }
  const password = form.password
  if (!props.user && !password) {
    error.value = '请给新账号设置密码'
    return
  }
  if (password && password.length < 4) {
    error.value = '密码至少 4 位'
    return
  }
  emit('save', {
    id: props.user?.id ?? newId(),
    name,
    username,
    password,
    passwordHash: props.user?.passwordHash ?? '',
    salt: props.user?.salt ?? '',
    shareIds: form.shareIds.slice(),
    enabled: form.enabled,
    created: props.user?.created ?? '',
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

.picks {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 210px;
  overflow: auto;
  padding: 6px;
  border-radius: var(--radius-ctl);
  background: var(--field);
  border: 1px solid var(--border);
}

.pick {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 9px;
  border-radius: calc(var(--radius-ctl) - 2px);
  cursor: pointer;
  transition: background 0.15s;
}

.pick:hover {
  background: var(--card-hi);
}

.pick.on {
  background: var(--accent-soft);
}

.pick input {
  width: 15px;
  height: 15px;
  accent-color: var(--accent);
  cursor: pointer;
}

.pick-name {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
