<template>
  <div>
    <PageTitle title="访问日志" sub="记录浏览、下载、上传和管理动作，保留天数在设置里调整">
      <button class="btn btn-sm" @click="load">
        <RefreshCw :size="14" />
        刷新
      </button>
    </PageTitle>

    <div class="card toolbar">
      <div class="segmented">
        <button v-for="item in dayOptions" :key="item.value" :class="{ on: days === item.value }" @click="setDays(item.value)">
          {{ item.label }}
        </button>
      </div>
      <div class="segmented">
        <button v-for="item in filters" :key="item.value" :class="{ on: filter === item.value }" @click="filter = item.value">
          {{ item.label }}
        </button>
      </div>
      <span class="muted">{{ filtered.length }} 条</span>
    </div>

    <section class="card table-card">
      <div v-if="loading" class="state-box">
        <span class="spinner" />
        <span>正在读取…</span>
      </div>

      <div v-else-if="error" class="state-box">
        <span class="state-title">{{ error }}</span>
        <button class="btn btn-sm" @click="load">重试</button>
      </div>

      <div v-else-if="!filtered.length" class="state-box">
        <span class="state-title">这段时间还没有访问记录</span>
        <span>别人通过网页端浏览或下载文件后，这里会有记录。</span>
      </div>

      <table v-else class="table">
        <colgroup>
          <col style="width: 150px" />
          <col style="width: 130px" />
          <col style="width: 110px" />
          <col style="width: 78px" />
          <col style="width: 130px" />
          <col />
          <col style="width: 90px" />
          <col style="width: 76px" />
        </colgroup>
        <thead>
          <tr>
            <th>时间</th>
            <th>IP</th>
            <th>用户</th>
            <th>操作</th>
            <th>共享</th>
            <th>对象</th>
            <th>大小</th>
            <th>状态</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(row, index) in filtered" :key="index">
            <td>{{ row.time }}</td>
            <td>{{ row.ip }}</td>
            <td :title="row.user ?? ''">{{ row.user ?? '—' }}</td>
            <td>{{ actionLabel(row.action) }}</td>
            <td :title="row.share">{{ row.share }}</td>
            <td class="ellipsis" :title="row.target">{{ row.target }}</td>
            <td>{{ fmtSize(row.size) }}</td>
            <td>
              <span class="chip" :class="row.ok ? 'chip-ok' : 'chip-danger'" :title="row.note ?? ''">
                {{ row.ok ? '成功' : '失败' }}
              </span>
            </td>
          </tr>
        </tbody>
      </table>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { RefreshCw } from '@lucide/vue'

import { api, type AccessEntry } from '../api'
import type { AppErr } from '../api/client'
import PageTitle from '../components/PageTitle.vue'
import { actionGroup, actionLabel, fmtSize } from '../lib/format'

type Filter = 'all' | 'download' | 'upload' | 'manage'

const dayOptions = [
  { value: 1, label: '今天' },
  { value: 7, label: '近 7 天' },
  { value: 30, label: '近 30 天' },
  { value: 90, label: '近 90 天' },
]
const filters: { value: Filter; label: string }[] = [
  { value: 'all', label: '全部' },
  { value: 'download', label: '下载' },
  { value: 'upload', label: '上传' },
  { value: 'manage', label: '管理' },
]

const days = ref(7)
const filter = ref<Filter>('all')
const rows = ref<AccessEntry[]>([])
const loading = ref(true)
const error = ref('')

const filtered = computed(() =>
  rows.value.filter((row) => filter.value === 'all' || actionGroup(row.action) === filter.value),
)

async function load() {
  loading.value = true
  error.value = ''
  try {
    rows.value = await api.readLogs(days.value)
  } catch (e) {
    error.value = (e as AppErr).message
  } finally {
    loading.value = false
  }
}

function setDays(value: number) {
  days.value = value
}

watch(days, load)
onMounted(load)
</script>

<style scoped>
.toolbar {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  padding: 10px 12px;
}

.table-card {
  margin-top: 10px;
  overflow: hidden;
}

.chip-danger {
  color: var(--danger);
  background: var(--danger-soft);
}
</style>
