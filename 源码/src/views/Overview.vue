<template>
  <div>
    <PageTitle title="概览" sub="把这台电脑上的文件夹，分享给同一局域网里的手机和其他电脑">
      <button class="btn btn-sm btn-ghost" @click="loadLogs">
        <RefreshCw :size="14" />
        刷新
      </button>
    </PageTitle>

    <div class="hero-grid">
      <section class="card hero">
        <div class="hero-top">
          <span class="status-dot" :class="{ live: running }" />
          <div class="hero-text">
            <div class="hero-title">{{ running ? '服务运行中' : '服务已停止' }}</div>
            <div class="hero-sub">
              {{ running
                ? `端口 ${app.service?.port} · ${app.service?.bindLan ? '局域网内可访问' : '仅本机可访问'}`
                : '启动服务后，别的设备才能打开这个地址' }}
            </div>
          </div>
          <button
            v-if="showQr"
            class="btn qr-open-btn"
            type="button"
            @click="qrOpen = true"
          >
            <QrCode :size="15" />
            二维码
          </button>
          <button class="btn" :class="{ 'btn-primary': !running }" :disabled="busy" @click="toggleService">
            <component :is="running ? Square : Play" :size="15" />
            {{ busy ? '处理中…' : running ? '停止服务' : '启动服务' }}
          </button>
        </div>

        <div class="urls">
          <div v-for="url in urls" :key="url" class="url-row">
            <button class="url" type="button" title="点击用浏览器打开" @click="openInBrowser(url)">
              {{ url }}
            </button>
            <button class="icon-btn" type="button" title="在浏览器中打开" @click="openInBrowser(url)">
              <ExternalLink :size="15" />
            </button>
            <button class="icon-btn" type="button" title="复制地址" @click="copy(url)">
              <Copy :size="15" />
            </button>
          </div>
          <div v-if="!urls.length" class="hint">启动服务后在这里显示访问地址</div>
          <div v-else-if="!running" class="hint">
            服务还没启动，点上面的地址会先自动启动服务再打开浏览器。
          </div>
        </div>

        <div v-if="running" class="firewall">
          {{ app.service?.bindLan
            ? 'Windows 第一次启动服务时会弹防火墙提示，请勾选「专用网络」并允许访问。'
            : '当前是「仅本机」，别的设备连不上；要共享给手机或其他电脑，去设置里把监听范围改成「局域网」。' }}
        </div>

        <div v-if="accessOn" class="firewall">
          已开启账号访问：别人打开网页要先登录，只看到分配给自己的目录。
        </div>

        <div v-if="!running" class="start-hint">
          想让服务自己开启？到
          <button class="link-btn" type="button" @click="nav.page = 'settings'">设置 → 启动</button>
          里打开「程序启动时自动开启服务」或「开机自动启动程序」。
        </div>
      </section>

      <section class="card qr-card">
        <div v-if="showQr" class="qr-box" v-html="qr" />
        <div v-else class="qr-empty">
          <QrCode :size="30" />
          <span>{{ running ? '仅本机可访问，二维码用不上' : '启动后显示二维码' }}</span>
        </div>
        <div class="qr-cap">
          {{ showQr ? '手机扫码打开' : running ? '需要先在设置里切到「局域网」' : '' }}
        </div>
      </section>
    </div>

    <div v-if="!shareCount" class="card banner">
      <div class="banner-text">
        <div class="banner-title">还没有共享目录</div>
        <div class="hint">添加一个文件夹，网页端才会出现内容。</div>
      </div>
      <button class="btn btn-sm btn-primary" @click="nav.page = 'shares'">添加共享</button>
    </div>

    <div class="stats">
      <div class="card stat">
        <div class="stat-top"><span class="stat-label">共享目录</span><FolderOpen :size="15" /></div>
        <div class="stat-value">{{ stats?.shares ?? shareCount }}</div>
      </div>
      <div class="card stat">
        <div class="stat-top"><span class="stat-label">今日访问</span><Users :size="15" /></div>
        <div class="stat-value">{{ stats?.todayVisits ?? 0 }}</div>
      </div>
      <div class="card stat">
        <div class="stat-top"><span class="stat-label">今日下载</span><Download :size="15" /></div>
        <div class="stat-value">{{ stats?.todayDownloads ?? 0 }}</div>
      </div>
      <div class="card stat">
        <div class="stat-top"><span class="stat-label">今日上传</span><Upload :size="15" /></div>
        <div class="stat-value">{{ stats?.todayUploads ?? 0 }}</div>
      </div>
    </div>

    <section class="card recent">
      <div class="card-head">
        <h2>最近访问</h2>
        <button class="btn btn-sm btn-ghost" @click="nav.page = 'logs'">查看全部</button>
      </div>

      <div v-if="recentLoading" class="state-box">
        <span class="spinner" />
        <span>正在读取…</span>
      </div>
      <div v-else-if="recentError" class="state-box">
        <span class="state-title">{{ recentError }}</span>
        <button class="btn btn-sm" @click="loadLogs">重试</button>
      </div>
      <div v-else-if="!logs.length" class="state-box">
        <span class="state-title">还没有访问记录</span>
        <span>别人打开网页端后，这里会显示浏览和下载记录。</span>
      </div>
      <table v-else class="table">
        <colgroup>
          <col style="width: 150px" />
          <col style="width: 130px" />
          <col style="width: 80px" />
          <col style="width: 130px" />
          <col />
          <col style="width: 90px" />
        </colgroup>
        <thead>
          <tr>
            <th>时间</th>
            <th>IP</th>
            <th>操作</th>
            <th>共享</th>
            <th>对象</th>
            <th>大小</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(row, index) in logs" :key="index">
            <td>{{ row.time }}</td>
            <td>{{ row.ip }}</td>
            <td>{{ actionLabel(row.action) }}</td>
            <td :title="row.share">{{ row.share }}</td>
            <td class="ellipsis" :title="row.target">{{ row.target }}</td>
            <td>{{ fmtSize(row.size) }}</td>
          </tr>
        </tbody>
      </table>
    </section>

    <Modal :open="qrOpen" title="扫码访问" @close="qrOpen = false">
      <div class="qr-modal">
        <div v-if="showQr && qr" class="qr-box-lg" v-html="qr" />
        <div class="hint">手机连同一个 Wi-Fi，扫码直接打开共享页。</div>
        <div v-if="urls.length" class="qr-url">{{ urls[0] }}</div>
      </div>
      <template #foot>
        <button class="btn btn-primary" type="button" @click="qrOpen = false">关闭</button>
      </template>
    </Modal>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { Copy, Download, ExternalLink, FolderOpen, Play, QrCode, RefreshCw, Square, Upload, Users } from '@lucide/vue'

import { api, type AccessEntry } from '../api'
import type { AppErr } from '../api/client'
import Modal from '../components/Modal.vue'
import PageTitle from '../components/PageTitle.vue'
import { actionLabel, fmtSize } from '../lib/format'
import { app, applyService, nav, refreshStats, toast } from '../store/app'

const busy = ref(false)
const qrOpen = ref(false)
const logs = ref<AccessEntry[]>([])
const recentLoading = ref(true)
const recentError = ref('')

const running = computed(() => app.service?.running ?? false)
const urls = computed(() => app.service?.urls ?? [])
const accessOn = computed(() => app.settings?.access?.enabled ?? false)
const qr = computed(() => app.service?.qr ?? null)
const showQr = computed(() => running.value && (app.service?.bindLan ?? false) && !!qr.value)
const shareCount = computed(() => app.settings?.shares.filter((s) => s.enabled).length ?? 0)
const stats = computed(() => app.stats)

async function toggleService() {
  busy.value = true
  try {
    const info = running.value ? await api.stopService() : await api.startService()
    applyService(info)
    await refreshStats()
    toast(info.running ? '服务已启动' : '服务已停止', 'ok')
  } catch (e) {
    toast((e as AppErr).message, 'bad')
  } finally {
    busy.value = false
  }
}

async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    toast('地址已复制', 'ok')
  } catch {
    toast('复制失败，请手动选择地址', 'bad')
  }
}

async function openInBrowser(url: string) {
  // 服务没开就点地址，浏览器只会显示「拒绝连接」——先把服务启动起来再打开。
  if (!running.value) {
    busy.value = true
    try {
      const info = await api.startService()
      applyService(info)
      void refreshStats()
      if (!info.running) {
        toast('服务没能启动，请到设置里换个端口再试', 'bad')
        return
      }
      toast('服务已启动', 'ok')
    } catch (e) {
      toast((e as AppErr).message, 'bad')
      return
    } finally {
      busy.value = false
    }
  }
  try {
    await api.openUrl(url)
  } catch (e) {
    toast((e as AppErr).message, 'bad')
  }
}

async function loadLogs() {
  recentLoading.value = true
  recentError.value = ''
  try {
    logs.value = (await api.readLogs(1)).slice(0, 8)
  } catch (e) {
    recentError.value = (e as AppErr).message
  } finally {
    recentLoading.value = false
  }
}

onMounted(() => {
  void loadLogs()
  void refreshStats()
})

watch(
  () => app.service?.running,
  () => void loadLogs(),
)
</script>

<style scoped>
.hero-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 224px;
  gap: 12px;
  align-items: stretch;
}

.hero {
  padding: 18px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.hero-top {
  display: flex;
  align-items: center;
  gap: 11px;
  flex-wrap: wrap;
}

.status-dot {
  width: 10px;
  height: 10px;
  flex: none;
  border-radius: var(--radius-pill);
  background: var(--text-dim);
}

.status-dot.live {
  background: var(--ok);
  box-shadow: 0 0 0 4px var(--ok-soft);
}

.hero-text {
  flex: 1;
  min-width: 0;
}

.hero-title {
  font-size: 15px;
  font-weight: 600;
}

.hero-sub {
  margin-top: 2px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.urls {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.url-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 5px 5px 10px;
  background: var(--field);
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
}

.url {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  color: var(--info);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  user-select: text;
  background: none;
  border: 0;
  padding: 0;
  text-align: left;
  cursor: pointer;
}

.url:hover {
  text-decoration: underline;
}

.firewall {
  font-size: var(--fs-sm);
  color: var(--warn);
  background: var(--warn-soft);
  border-radius: var(--radius-sm);
  padding: 7px 10px;
}

.start-hint {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.7;
}

.link-btn {
  background: none;
  border: 0;
  padding: 0;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
}

.link-btn:hover {
  text-decoration: underline;
}

.qr-card {
  padding: 14px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
}

.qr-box {
  width: 172px;
  height: 172px;
  padding: 9px;
  border-radius: var(--radius-panel);
  background: var(--qr-bg);
}

.qr-box :deep(svg) {
  display: block;
  width: 100%;
  height: 100%;
}

.qr-empty {
  width: 172px;
  height: 172px;
  border-radius: var(--radius-panel);
  border: 1px dashed var(--border-hi);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  color: var(--text-dim);
  font-size: var(--fs-sm);
  text-align: center;
}

.qr-cap {
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.banner {
  margin-top: 12px;
  padding: 14px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.banner-title {
  font-weight: 600;
  font-size: var(--fs);
}

.stats {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 12px;
  margin-top: 12px;
}

.stat {
  padding: 13px 14px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.stat-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  color: var(--text-dim);
}

.stat-label {
  font-size: var(--fs-sm);
}

.stat-value {
  font-size: 22px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.recent {
  margin-top: 12px;
  overflow: hidden;
}

.card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 14px;
  border-bottom: 1px solid var(--border);
}

.card-head h2 {
  font-size: 14px;
  font-weight: 600;
}

@media (max-width: 1080px) {
  .hero-grid {
    grid-template-columns: 1fr;
  }

  .qr-card {
    display: none;
  }
}

@media (max-width: 900px) {
  .stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (min-width: 1081px) {
  .qr-open-btn {
    display: none;
  }
}

.qr-modal {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 4px 0 6px;
}

.qr-box-lg {
  width: 220px;
  height: 220px;
  padding: 10px;
  border-radius: var(--radius-panel);
  background: var(--qr-bg);
}

.qr-box-lg :deep(svg) {
  display: block;
  width: 100%;
  height: 100%;
}

.qr-url {
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  color: var(--info);
  word-break: break-all;
  text-align: center;
  user-select: text;
}
</style>
