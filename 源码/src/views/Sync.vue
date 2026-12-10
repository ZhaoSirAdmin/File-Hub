<template>
  <div>
    <PageTitle title="同步文件夹" sub="把对方共享的目录放到本机（比如桌面），两边自动保持一样">
      <button class="btn btn-sm btn-ghost" type="button" @click="helpOpen = true">
        <Info :size="14" />
        同步说明
      </button>
      <button class="btn btn-sm btn-primary" @click="openNew">
        <Plus :size="15" />
        新增同步
      </button>
    </PageTitle>

    <section v-if="!syncs.length" class="card empty">
      <div class="empty-icon"><RefreshCw :size="26" /></div>
      <div class="empty-title">还没有同步文件夹</div>
      <div class="empty-sub">
        填上对方电脑的地址（对方也要运行传输助手），选一个共享目录，再选一个本机文件夹（可以放桌面），之后两边自动保持一样。
      </div>
      <button class="btn btn-primary" @click="openNew">新建同步</button>
    </section>

    <div v-else class="sync-list">
      <div v-for="item in rows" :key="item.id" class="card sync-row">
        <div class="sync-info">
          <div class="sync-icon"><RefreshCw :size="18" :class="{ spin: item.status === 'syncing' }" /></div>
          <div class="sync-text">
            <div class="name-line">
              <span class="name" :title="item.name">{{ item.name }}</span>
              <span class="chip" :class="item.mode === 'two_way' ? 'chip-ok' : 'chip-warn'">
                {{ item.mode === 'two_way' ? '双向' : '仅下载' }}
              </span>
              <span class="chip" :class="statusClass(item.status)">{{ statusLabel(item.status) }}</span>
              <span v-if="!item.enabled" class="chip">已停用</span>
            </div>
            <div class="line" :title="`${item.remoteUrl} · ${item.shareName}`">
              远端：{{ item.remoteUrl }} · {{ item.shareName }}
            </div>
            <div class="line mono" :title="item.localPath">本机：{{ item.localPath }}</div>
            <div class="line status-line">
              <span :class="{ 'err-text': item.status === 'error' }">{{ item.message }}</span>
              <span v-if="item.lastSync" class="muted">上次同步 {{ item.lastSync }}</span>
            </div>
            <div v-if="hasCounts(item)" class="counts">
              下载 {{ item.downloaded }} · 上传 {{ item.uploaded }} · 删除 {{ item.deleted }}
              <span v-if="item.conflicts"> · 冲突 {{ item.conflicts }}</span>
            </div>
          </div>
        </div>

        <div class="sync-actions">
          <Toggle :model-value="item.enabled" @update:model-value="toggle(item)" />
          <button
            class="btn btn-sm"
            type="button"
            :disabled="item.status === 'syncing' || busyId === item.id || !item.enabled"
            @click="runSync(item.id)"
          >
            <RefreshCw :size="14" />
            立即同步
          </button>
          <button class="btn btn-sm" type="button" @click="openFolder(item)">打开</button>
          <button class="icon-btn" type="button" title="编辑" @click="openEdit(item)">
            <Pencil :size="15" />
          </button>
          <button class="icon-btn danger" type="button" title="删除" @click="askDelete(item)">
            <Trash2 :size="15" />
          </button>
        </div>
      </div>
    </div>

    <p v-if="error" class="err-text">{{ error }}</p>

    <SyncEditor :open="editorOpen" :item="editing" @close="editorOpen = false" @save="saveSync" />

    <Modal :open="helpOpen" title="同步说明" @close="helpOpen = false">
      <div class="help-list">
        <p>1. 对方电脑也要运行「传输助手」，并开着共享服务。</p>
        <p>2. 删除会进各自电脑的回收站，可以从回收站找回。</p>
        <p>3. 同一条文件两边都改过时，会保留一份「冲突副本」，不会直接覆盖。</p>
        <p>4. 改动后最迟等一个同步间隔就会同步，点「立即同步」可以马上执行。</p>
      </div>
      <template #foot>
        <button class="btn btn-primary" type="button" @click="helpOpen = false">知道了</button>
      </template>
    </Modal>

    <ConfirmDialog
      :open="confirmOpen"
      title="删除同步"
      :message="`确定删除同步「${deleting?.name ?? ''}」吗？只删除同步设置，不会删除本机和对方文件夹里的任何文件。`"
      ok-text="删除"
      danger
      @close="confirmOpen = false"
      @confirm="removeSync"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { Pencil, Info, Plus, RefreshCw, Trash2 } from '@lucide/vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import { api, type Settings, type SyncFolder, type SyncOverview } from '../api'
import type { AppErr } from '../api/client'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import Modal from '../components/Modal.vue'
import PageTitle from '../components/PageTitle.vue'
import SyncEditor from '../components/SyncEditor.vue'
import Toggle from '../components/Toggle.vue'
import { app, applyService, toast } from '../store/app'

const syncs = computed(() => app.settings?.syncs ?? [])
const rows = ref<SyncOverview[]>([])
const error = ref('')
const editorOpen = ref(false)
const helpOpen = ref(false)
const editing = ref<SyncOverview | null>(null)
const confirmOpen = ref(false)
const deleting = ref<SyncOverview | null>(null)
const busyId = ref('')

let timer: number | undefined
let unlisten: UnlistenFn | undefined

async function load() {
  try {
    rows.value = await api.syncOverview()
    error.value = ''
  } catch (e) {
    error.value = (e as AppErr).message
  }
}

async function persist(next: SyncFolder[], successText: string): Promise<boolean> {
  if (!app.settings) return false
  const settings: Settings = { ...app.settings, syncs: next }
  try {
    const info = await api.saveSettings(settings)
    app.settings = settings
    applyService(info)
    await load()
    toast(successText, 'ok')
    return true
  } catch (e) {
    toast((e as AppErr).message, 'bad')
    return false
  }
}

function statusLabel(status: string) {
  if (status === 'syncing') return '同步中'
  if (status === 'error') return '出错'
  if (status === 'off') return '已停用'
  return '已同步'
}

function statusClass(status: string) {
  if (status === 'syncing') return 'chip-info'
  if (status === 'error') return 'chip-danger'
  if (status === 'off') return ''
  return 'chip-ok'
}

function hasCounts(item: SyncOverview) {
  return !!item.lastSync && (item.downloaded > 0 || item.uploaded > 0 || item.deleted > 0 || item.conflicts > 0)
}

function openNew() {
  editing.value = null
  editorOpen.value = true
}

function openEdit(item: SyncOverview) {
  editing.value = item
  editorOpen.value = true
}

async function saveSync(folder: SyncFolder) {
  const list = syncs.value.slice()
  if (
    list.some(
      (s) => s.id !== folder.id && s.localPath.toLowerCase() === folder.localPath.toLowerCase(),
    )
  ) {
    toast('这个本地文件夹已经用于另一个同步', 'bad')
    return
  }
  const index = list.findIndex((s) => s.id === folder.id)
  if (index >= 0) list[index] = folder
  else list.push(folder)
  const ok = await persist(list, '同步设置已保存')
  if (!ok) return
  editorOpen.value = false
  if (folder.enabled) void runSync(folder.id)
}

async function toggle(item: SyncOverview) {
  const next = syncs.value.map((s) => (s.id === item.id ? { ...s, enabled: !s.enabled } : s))
  const ok = await persist(next, item.enabled ? '已停用同步' : '已启用同步')
  if (ok && !item.enabled) void runSync(item.id)
}

async function runSync(id: string) {
  busyId.value = id
  try {
    const status = await api.syncNow(id)
    await load()
    if (status.state === 'error') toast(status.message, 'bad')
  } catch (e) {
    toast((e as AppErr).message, 'bad')
  } finally {
    busyId.value = ''
  }
}

async function openFolder(item: SyncOverview) {
  try {
    await api.ensureDir(item.localPath)
    await api.openPath(item.localPath)
  } catch (e) {
    toast((e as AppErr).message, 'bad')
  }
}

function askDelete(item: SyncOverview) {
  deleting.value = item
  confirmOpen.value = true
}

async function removeSync() {
  if (!deleting.value) return
  const ok = await persist(
    syncs.value.filter((s) => s.id !== deleting.value?.id),
    '已删除同步设置，文件都保留',
  )
  if (ok) {
    confirmOpen.value = false
    deleting.value = null
  }
}

onMounted(async () => {
  await load()
  timer = window.setInterval(() => void load(), 2500)
  unlisten = await listen('sync-status', () => {
    void load()
  })
})

onUnmounted(() => {
  window.clearInterval(timer)
  unlisten?.()
})
</script>

<style scoped>
.tip {
  display: none;
}

.help-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
  font-size: var(--fs);
  color: var(--text-sub);
  line-height: 1.7;
}

.help-list p {
  margin: 0;
}

.empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 52px 20px;
  text-align: center;
  margin-top: 10px;
}

.empty-icon {
  width: 54px;
  height: 54px;
  border-radius: var(--radius-card);
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
}

.empty-title {
  font-size: 15px;
  font-weight: 600;
}

.empty-sub {
  max-width: 460px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.7;
}

.sync-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.sync-row {
  display: flex;
  align-items: flex-start;
  gap: 14px;
  padding: 14px 16px;
  flex-wrap: wrap;
}

.sync-info {
  flex: 1;
  min-width: 0;
  display: flex;
  gap: 12px;
}

.sync-icon {
  width: 38px;
  height: 38px;
  flex: none;
  border-radius: var(--radius-ctl);
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
}

.spin {
  animation: spin 1.1s linear infinite;
}

.sync-text {
  flex: 1;
  min-width: 0;
}

.name-line {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

.name {
  font-size: var(--fs);
  font-weight: 600;
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.line {
  margin-top: 4px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mono {
  font-family: var(--font-mono);
}

.status-line {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  color: var(--text-sub);
}

.counts {
  margin-top: 4px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  font-variant-numeric: tabular-nums;
}

.sync-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex: none;
}

.icon-btn.danger:hover {
  background: var(--danger-soft);
  color: var(--danger);
}
</style>
