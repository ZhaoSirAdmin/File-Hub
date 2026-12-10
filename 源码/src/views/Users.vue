<template>
  <div>
    <PageTitle title="用户管理" sub="给网页端开账号：开启后必须先登录，每个账号只看得到分配给自己的目录">
      <span v-if="busy" class="hint">保存中…</span>
      <button class="btn btn-sm btn-primary" type="button" :disabled="busy" @click="openNew">
        <Plus :size="14" />
        新增账号
      </button>
    </PageTitle>

    <section class="card section">
      <div class="line">
        <div class="line-text">
          <div class="label">开启账号访问</div>
          <div class="hint">关闭时谁打开网址都能浏览；开启后必须先输入用户名和密码。</div>
        </div>
        <Toggle :model-value="access.enabled" @update:model-value="toggleEnabled" />
      </div>

      <p v-if="access.enabled" class="hint enabled-note">
        已开启：别人打开网址会先看到登录页；桌面端自己和本机文件不受影响。
      </p>
      <p v-else class="hint">现在是「谁打开网址都能看」的状态。想只让自己指定的人访问，打开上面的开关并添加账号。</p>

      <div v-if="users.length" class="user-list">
        <div v-for="item in users" :key="item.id" class="user-row">
          <div class="avatar">{{ initial(item.name) }}</div>
          <div class="user-text">
            <div class="name-line">
              <span class="name">{{ item.name }}</span>
              <span class="username mono">{{ item.username }}</span>
              <span v-if="!item.enabled" class="chip">已停用</span>
            </div>
            <div class="scope">{{ scopeText(item) }}</div>
          </div>
          <div class="user-actions">
            <button class="icon-btn" type="button" title="编辑" @click="openEdit(item)">
              <Pencil :size="15" />
            </button>
            <button class="icon-btn danger" type="button" title="删除" @click="askDelete(item)">
              <Trash2 :size="15" />
            </button>
          </div>
        </div>
      </div>

      <div v-else class="empty">
        <div class="empty-text">
          <strong>还没有账号</strong>
          <span>添加账号时可以勾选他能看到的共享目录，比如只给同事看「公司资料」。</span>
        </div>
        <button class="btn btn-sm" type="button" @click="openNew">
          <Plus :size="14" />
          新增账号
        </button>
      </div>

      <p v-if="access.enabled && users.length" class="hint">
        提示：其它设备用「同步文件夹」连这台电脑时，要靠共享目录自己的访问密码，跟这里的账号是两回事。
      </p>
    </section>

    <UserEditor
      :open="editorOpen"
      :user="editing"
      :shares="shares"
      :taken="takenNames"
      @close="editorOpen = false"
      @save="saveUser"
    />

    <ConfirmDialog
      :open="confirmOpen"
      title="删除账号"
      :message="`确定删除账号「${deleting?.name ?? ''}」吗？这个用户名立刻不能再登录。`"
      ok-text="删除"
      danger
      @close="confirmOpen = false"
      @confirm="removeUser"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { Pencil, Plus, Trash2 } from '@lucide/vue'

import { api, type Access, type AccessUser, type Settings } from '../api'
import type { AppErr } from '../api/client'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import PageTitle from '../components/PageTitle.vue'
import Toggle from '../components/Toggle.vue'
import UserEditor from '../components/UserEditor.vue'
import { app, applyService, toast } from '../store/app'

const access = computed<Access>(() => app.settings?.access ?? { enabled: false, users: [] })
const users = computed(() => access.value.users)
const shares = computed(() => app.settings?.shares ?? [])
const editorOpen = ref(false)
const editing = ref<AccessUser | null>(null)
const confirmOpen = ref(false)
const deleting = ref<AccessUser | null>(null)
const busy = ref(false)

const takenNames = computed(() =>
  users.value
    .filter((u) => u.id !== editing.value?.id)
    .map((u) => u.username.toLowerCase()),
)

function initial(name: string) {
  return (name || '?').trim().slice(0, 1).toUpperCase()
}

function scopeText(user: AccessUser) {
  const allowed = shares.value.filter((s) => user.shareIds.includes(s.id))
  if (!allowed.length) return '还没有分配任何目录，登录后什么都看不到'
  if (allowed.length === shares.value.length) return '可以访问全部 ' + allowed.length + ' 个目录'
  return '可访问：' + allowed.map((s) => s.name).join('、')
}

async function persist(next: Access): Promise<boolean> {
  if (!app.settings) return false
  busy.value = true
  const settings: Settings = { ...app.settings, access: next }
  try {
    const info = await api.saveSettings(settings)
    app.settings = {
      ...settings,
      access: { ...next, users: next.users.map((u) => ({ ...u, password: '' })) },
    }
    applyService(info)
    return true
  } catch (e) {
    toast((e as AppErr).message, 'bad')
    return false
  } finally {
    busy.value = false
  }
}

async function toggleEnabled(value: boolean) {
  if (value && !users.value.length) {
    toast('先添加一个账号，再开启访问控制', 'bad')
    return
  }
  if (await persist({ ...access.value, enabled: value })) {
    toast(value ? '已开启账号访问' : '已关闭账号访问', 'ok')
  }
}

function openNew() {
  editing.value = null
  editorOpen.value = true
}

function openEdit(user: AccessUser) {
  editing.value = { ...user }
  editorOpen.value = true
}

async function saveUser(user: AccessUser) {
  if (!user.shareIds.length && access.value.enabled) {
    toast('这个账号还没勾选任何目录，登录后会看到一个空页面', 'bad')
  }
  const list = users.value.slice()
  const index = list.findIndex((u) => u.id === user.id)
  if (index >= 0) list[index] = user
  else list.push(user)
  if (await persist({ ...access.value, users: list })) {
    editorOpen.value = false
    toast('账号已保存', 'ok')
  }
}

function askDelete(user: AccessUser) {
  deleting.value = user
  confirmOpen.value = true
}

async function removeUser() {
  if (!deleting.value) return
  const next = users.value.filter((u) => u.id !== deleting.value?.id)
  const enabled = next.length ? access.value.enabled : false
  if (await persist({ enabled, users: next })) {
    confirmOpen.value = false
    deleting.value = null
    toast('账号已删除', 'ok')
  }
}
</script>

<style scoped>
.section {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.line {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
}

.line-text {
  flex: 1;
  min-width: 0;
}

.label {
  font-size: var(--fs);
  font-weight: 600;
}

.enabled-note {
  color: var(--accent);
}

.user-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.user-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 10px;
  border-radius: var(--radius-ctl);
  background: var(--card-hi);
}

.avatar {
  width: 30px;
  height: 30px;
  flex: none;
  border-radius: 50%;
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 13px;
  font-weight: 600;
}

.user-text {
  flex: 1;
  min-width: 0;
}

.name-line {
  display: flex;
  align-items: center;
  gap: 7px;
  flex-wrap: wrap;
}

.name {
  font-size: var(--fs);
  font-weight: 600;
}

.username {
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.scope {
  margin-top: 2px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.user-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: none;
}

.icon-btn.danger:hover {
  background: var(--danger-soft);
  color: var(--danger);
}

.empty {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 14px;
  border-radius: var(--radius-ctl);
  background: var(--card-hi);
}

.empty-text {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.empty-text strong {
  color: var(--text);
  font-size: var(--fs);
  font-weight: 600;
}

.mono {
  font-family: var(--font-mono);
}
</style>
