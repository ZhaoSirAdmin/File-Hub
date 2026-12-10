<template>
  <Modal :open="open" :title="item ? '编辑同步文件夹' : '新增同步文件夹'" @close="$emit('close')">
    <div class="field">
      <label>对方地址</label>
      <div class="row">
        <input
          v-model="form.remoteUrl"
          class="input"
          placeholder="http://192.168.1.10:8080"
          @keyup.enter="loadShares"
        />
        <button class="btn btn-sm" type="button" :disabled="loadingShares" @click="loadShares">
          {{ loadingShares ? '连接中…' : '获取共享' }}
        </button>
      </div>
      <span v-if="remoteError" class="err-text">{{ remoteError }}</span>
      <span v-else class="hint">填对方电脑「概览」页显示的地址，例如 http://192.168.1.10:8080。</span>
    </div>

    <div class="field">
      <label>共享目录</label>
      <select v-model="form.shareId" class="select" @change="onShareChange">
        <option value="" disabled>{{ shares.length ? '选择一个共享目录' : '先点「获取共享」' }}</option>
        <option v-for="share in shares" :key="share.id" :value="share.id">
          {{ share.name }}（{{ share.writable ? '可写' : '只读' }}{{ share.hasPassword ? ' · 需要密码' : '' }}）
        </option>
      </select>
    </div>

    <div v-if="selectedShare?.hasPassword" class="field">
      <label>访问密码</label>
      <input
        v-model="form.password"
        class="input"
        type="password"
        placeholder="对方没设密码就留空"
        autocomplete="off"
      />
      <span class="hint">这个共享需要密码，填对方设置的访问密码。</span>
    </div>
    <p v-else-if="selectedShare" class="hint password-off">这个共享没有设置密码，不用填。</p>

    <div class="field">
      <label>保存到本机</label>
      <PathInput v-model="form.localPath" kind="dir" />
      <div class="row-actions">
        <button class="btn btn-sm" type="button" @click="useDesktop">放到桌面</button>
        <span class="hint">会在桌面创建一个名为「{{ desktopName }}」的文件夹</span>
      </div>
      <span class="hint">也可以自己先建好文件夹，再点「选择…」。</span>
    </div>

    <div class="field">
      <label>同步方向</label>
      <div class="segmented">
        <button
          type="button"
          :class="{ on: form.mode === 'two_way' }"
          :disabled="!canTwoWay"
          @click="form.mode = 'two_way'"
        >
          双向同步
        </button>
        <button
          type="button"
          :class="{ on: form.mode === 'download_only' }"
          @click="form.mode = 'download_only'"
        >
          仅下载
        </button>
      </div>
      <span class="hint">双向：两边的新增、修改、删除都会同步；仅下载：只把对方的变化拉到本机。</span>
      <span v-if="selectedShare && !selectedShare.writable" class="hint">对方这个共享是只读的，只能选「仅下载」。</span>
    </div>

    <div class="field">
      <label>同步间隔</label>
      <select v-model.number="form.intervalSecs" class="select interval">
        <option :value="10">10 秒</option>
        <option :value="15">15 秒</option>
        <option :value="30">30 秒</option>
        <option :value="60">1 分钟</option>
        <option :value="300">5 分钟</option>
      </select>
      <span class="hint">改动后最迟等一个间隔就会同步，点「立即同步」可以马上执行。</span>
    </div>

    <div class="field row-field">
      <label>启用这个同步</label>
      <Toggle v-model="form.enabled" />
    </div>

    <p v-if="error" class="err-text">{{ error }}</p>
    <p v-else class="hint">
      首次同步会把两边内容合并；同一条文件两边都改过时，本机版本会留成「冲突副本」，不会直接覆盖。
    </p>

    <template #foot>
      <button class="btn" type="button" @click="$emit('close')">取消</button>
      <button class="btn btn-primary" type="button" @click="submit">保存</button>
    </template>
  </Modal>
</template>

<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'

import { api, type RemoteShare, type SyncFolder, type SyncOverview } from '../api'
import type { AppErr } from '../api/client'
import Modal from './Modal.vue'
import PathInput from './PathInput.vue'
import Toggle from './Toggle.vue'

const props = defineProps<{ open: boolean; item: SyncOverview | null }>()
const emit = defineEmits<{ close: []; save: [SyncFolder] }>()

const form = reactive({
  id: '',
  name: '',
  remoteUrl: '',
  shareId: '',
  shareName: '',
  password: '',
  localPath: '',
  mode: 'two_way' as 'two_way' | 'download_only',
  intervalSecs: 15,
  enabled: true,
})

const shares = ref<RemoteShare[]>([])
const loadingShares = ref(false)
const remoteError = ref('')
const error = ref('')

const selectedShare = computed(() => shares.value.find((s) => s.id === form.shareId) ?? null)
const canTwoWay = computed(() => (selectedShare.value ? selectedShare.value.writable : true))
const desktopName = computed(() => safeName(form.shareName || form.name || '共享文件夹'))

function safeName(raw: string) {
  const cleaned = raw
    .trim()
    .replace(/[\\/:*?"<>|]/g, '_')
    .replace(/[. ]+$/, '')
  return cleaned || '共享文件夹'
}

function newId() {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID()
  return 'sync' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8)
}

watch(
  () => props.open,
  (open) => {
    if (!open) return
    const source = props.item
    form.id = source?.id ?? ''
    form.name = source?.name ?? ''
    form.remoteUrl = source?.remoteUrl ?? ''
    form.shareId = source?.shareId ?? ''
    form.shareName = source?.shareName ?? ''
    form.password = source?.password ?? ''
    form.localPath = source?.localPath ?? ''
    form.mode = source?.mode ?? 'two_way'
    form.intervalSecs = source?.intervalSecs ?? 15
    form.enabled = source?.enabled ?? true
    shares.value = source
      ? [{ id: source.shareId, name: source.shareName, writable: true, hasPassword: !!source.password }]
      : []
    remoteError.value = ''
    error.value = ''
    if (form.remoteUrl) void loadShares()
  },
  { immediate: true },
)

function applyShareLimits() {
  const share = selectedShare.value
  if (!share) return
  if (!share.writable && form.mode === 'two_way') {
    form.mode = 'download_only'
  }
  if (!share.hasPassword) {
    form.password = ''
  }
}

function onShareChange() {
  const share = selectedShare.value
  if (!share) return
  const oldName = form.shareName
  form.shareName = share.name
  if (!form.name || form.name === oldName) form.name = share.name
  applyShareLimits()
}

async function loadShares() {
  if (!form.remoteUrl.trim()) {
    remoteError.value = '先填对方地址'
    return
  }
  loadingShares.value = true
  remoteError.value = ''
  try {
    const list = await api.fetchRemoteShares(form.remoteUrl.trim())
    shares.value = list
    if (!list.length) {
      remoteError.value = '对方还没有共享目录'
      return
    }
    const current = list.find((s) => s.id === form.shareId)
    if (!current) {
      const first = list[0]
      const oldName = form.shareName
      form.shareId = first.id
      form.shareName = first.name
      if (!form.name || form.name === oldName) form.name = first.name
    } else {
      form.shareName = current.name
    }
    applyShareLimits()
  } catch (e) {
    remoteError.value = (e as AppErr).message
  } finally {
    loadingShares.value = false
  }
}

async function useDesktop() {
  try {
    const desktop = await api.desktopDir()
    const target = desktop.replace(/[\\/]+$/, '') + '\\' + desktopName.value
    form.localPath = await api.ensureDir(target)
    error.value = ''
  } catch (e) {
    error.value = (e as AppErr).message
  }
}

function submit() {
  error.value = ''
  if (!form.remoteUrl.trim()) {
    error.value = '请填写对方地址'
    return
  }
  if (!form.shareId) {
    error.value = '请先获取并选择共享目录'
    return
  }
  if (!form.localPath) {
    error.value = '请选择或创建本机文件夹'
    return
  }
  if (selectedShare.value?.hasPassword && !form.password) {
    error.value = '这个共享需要密码'
    return
  }
  if (form.mode === 'two_way' && selectedShare.value && !selectedShare.value.writable) {
    form.mode = 'download_only'
  }
  emit('save', {
    id: form.id || newId(),
    name: form.name.trim() || form.shareName || '同步文件夹',
    remoteUrl: form.remoteUrl.trim(),
    shareId: form.shareId,
    shareName: form.shareName,
    password: form.password,
    localPath: form.localPath,
    mode: form.mode,
    intervalSecs: form.intervalSecs,
    enabled: form.enabled,
  })
}
</script>

<style scoped>
.row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.row-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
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

.interval {
  max-width: 180px;
}

.password-off {
  margin: -4px 0 14px;
  line-height: 1.6;
}
</style>
