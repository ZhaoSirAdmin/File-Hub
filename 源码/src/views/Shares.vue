<template>
  <div>
    <PageTitle title="共享目录" sub="每个目录可以单独设置只读 / 可写和访问密码">
      <button class="btn btn-sm btn-primary" @click="openNew">
        <Plus :size="15" />
        新增共享
      </button>
    </PageTitle>

    <section v-if="!shares.length" class="card empty">
      <div class="empty-icon"><FolderOpen :size="26" /></div>
      <div class="empty-title">还没有共享目录</div>
      <div class="empty-sub">选一个文件夹共享出去，手机和别的电脑打开网页端就能看到。</div>
      <button class="btn btn-primary" @click="openNew">选择文件夹</button>
    </section>

    <div v-else class="share-list">
      <div v-for="item in shares" :key="item.id" class="card share-row">
        <div class="share-info">
          <div class="share-icon"><FolderOpen :size="18" /></div>
          <div class="share-text">
            <div class="name-line">
              <span class="name" :title="item.name">{{ item.name }}</span>
              <span class="chip" :class="item.writable ? 'chip-ok' : 'chip-warn'">
                {{ item.writable ? '可写' : '只读' }}
              </span>
              <span v-if="item.password" class="chip chip-info">有密码</span>
              <span v-if="!item.enabled" class="chip">已停用</span>
              <span
                v-if="missing[item.id]"
                class="chip chip-danger"
                title="这个文件夹已经不存在，可能被移动或删除，网页端打开时会提示找不到"
              >
                文件夹不存在
              </span>
            </div>
            <div class="share-path ellipsis" :title="item.path">{{ item.path }}</div>
          </div>
        </div>

        <div class="share-actions">
          <Toggle :model-value="item.enabled" @update:model-value="toggleShare(item)" />
          <button class="btn btn-sm" type="button" @click="reveal(item)">打开</button>
          <button class="icon-btn" type="button" title="编辑" @click="openEdit(item)">
            <Pencil :size="15" />
          </button>
          <button class="icon-btn danger" type="button" title="删除" @click="askDelete(item)">
            <Trash2 :size="15" />
          </button>
        </div>
      </div>
    </div>

    <ShareEditor :open="editorOpen" :share="editing" @close="editorOpen = false" @save="saveShare" />

    <ConfirmDialog
      :open="confirmOpen"
      title="删除共享"
      :message="`确定删除共享「${deleting?.name ?? ''}」吗？只移除共享设置，不会删除文件夹里的文件。`"
      ok-text="删除"
      danger
      @close="confirmOpen = false"
      @confirm="removeShare"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { FolderOpen, Pencil, Plus, Trash2 } from '@lucide/vue'

import { api, type Settings, type Share } from '../api'
import type { AppErr } from '../api/client'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import PageTitle from '../components/PageTitle.vue'
import ShareEditor from '../components/ShareEditor.vue'
import Toggle from '../components/Toggle.vue'
import { app, applyService, refreshStats, toast } from '../store/app'

const shares = computed(() => app.settings?.shares ?? [])
const editorOpen = ref(false)
const editing = ref<Share | null>(null)
const confirmOpen = ref(false)
const deleting = ref<Share | null>(null)
/** 已确认不存在（或被移走）的共享目录，按共享 ID 记录 */
const missing = ref<Record<string, boolean>>({})

let checkSeq = 0

async function checkPaths() {
  const seq = ++checkSeq
  const list = shares.value
  const results = await Promise.all(
    list.map(async (share) => {
      try {
        const info = await api.checkPath(share.path)
        return [share.id, !info.exists || !info.isDir] as const
      } catch {
        return [share.id, false] as const
      }
    }),
  )
  if (seq !== checkSeq) return
  const next: Record<string, boolean> = {}
  for (const [id, bad] of results) next[id] = bad
  missing.value = next
}

onMounted(checkPaths)

watch(
  () => shares.value.map((s) => `${s.id}:${s.path}`).join('|'),
  () => void checkPaths(),
)

function openNew() {
  editing.value = null
  editorOpen.value = true
}

function openEdit(share: Share) {
  editing.value = { ...share }
  editorOpen.value = true
}

async function persist(next: Share[]): Promise<boolean> {
  if (!app.settings) return false
  const settings: Settings = { ...app.settings, shares: next }
  try {
    const info = await api.saveSettings(settings)
    app.settings = settings
    applyService(info)
    void refreshStats()
    toast('已保存', 'ok')
    return true
  } catch (e) {
    toast((e as AppErr).message, 'bad')
    return false
  }
}

async function saveShare(share: Share) {
  const list = shares.value.slice()
  const index = list.findIndex((s) => s.id === share.id)
  if (list.some((s) => s.id !== share.id && s.name.trim() === share.name.trim())) {
    toast('共享名称重复了，换一个名称', 'bad')
    return
  }
  if (list.some((s) => s.id !== share.id && s.path.toLowerCase() === share.path.toLowerCase())) {
    toast('这个文件夹已经共享过了', 'bad')
    return
  }
  if (index >= 0) list[index] = share
  else list.push(share)
  const ok = await persist(list)
  if (ok) editorOpen.value = false
}

async function toggleShare(share: Share) {
  const next = shares.value.map((s) => (s.id === share.id ? { ...s, enabled: !s.enabled } : s))
  await persist(next)
}

function askDelete(share: Share) {
  deleting.value = share
  confirmOpen.value = true
}

async function removeShare() {
  if (!deleting.value) return
  const ok = await persist(shares.value.filter((s) => s.id !== deleting.value?.id))
  if (ok) {
    confirmOpen.value = false
    deleting.value = null
  }
}

async function reveal(share: Share) {
  if (missing.value[share.id]) {
    toast('这个文件夹不存在，可能被移动或删除了', 'bad')
    return
  }
  try {
    await api.openPath(share.path)
  } catch (e) {
    if ((e as AppErr).code === 'NOT_FOUND') {
      missing.value[share.id] = true
      toast('这个文件夹不存在，可能被移动或删除了', 'bad')
      return
    }
    toast((e as AppErr).message, 'bad')
  }
}
</script>

<style scoped>
.empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 56px 20px;
  text-align: center;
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
  max-width: 380px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.7;
}

.share-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.share-row {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 14px 16px;
  flex-wrap: wrap;
}

.share-info {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 12px;
}

.share-icon {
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

.share-text {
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
  max-width: 320px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.share-path {
  margin-top: 3px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  font-family: var(--font-mono);
}

.share-actions {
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
