<template>
  <div>
    <PageTitle title="设置" sub="改完自动保存，不需要点保存按钮" />

    <div class="stack">
      <section class="card section">
        <div class="section-head">
          <div>
            <h2>启动</h2>
            <p>控制服务和程序什么时候自动启动</p>
          </div>
        </div>

        <div class="line">
          <div class="line-text">
            <div class="label">程序启动时自动开启服务</div>
            <div class="hint">打开程序就自动开始共享，不用每次手点「启动服务」。</div>
          </div>
          <Toggle v-model="form.autoStart" />
        </div>

        <div class="line">
          <div class="line-text">
            <div class="label">开机自动启动程序</div>
            <div class="hint">Windows 登录后自动打开传输助手，不需要管理员权限。</div>
          </div>
          <Toggle v-model="form.launchAtLogin" />
        </div>

        <div class="line">
          <div class="line-text">
            <div class="label">关闭窗口后留在托盘</div>
            <div class="hint">
              点右上角关闭按钮时窗口收进托盘，共享服务继续运行；从托盘图标可以重新打开，右键选「退出传输助手」才真正关闭。
            </div>
          </div>
          <Toggle v-model="form.closeToTray" />
        </div>

        <div v-if="form.launchAtLogin && !form.autoStart" class="hint warn-note">
          开机启动已打开，但「程序启动时自动开启服务」是关的，开机后服务不会自动启动。
        </div>
      </section>

      <section class="card section">
        <div class="section-head">
          <div>
            <h2>服务</h2>
            <p>HTTP 服务的运行状态</p>
          </div>
          <span class="chip" :class="running ? 'chip-ok' : ''">{{ running ? '运行中' : '已停止' }}</span>
        </div>
        <div class="line">
          <div class="line-text">
            <div class="label">访问地址</div>
            <div class="value mono">{{ urls.length ? urls.join('   ') : '—' }}</div>
          </div>
          <button class="btn" :class="{ 'btn-primary': !running }" :disabled="busy" @click="toggleService">
            <component :is="running ? Square : Play" :size="15" />
            {{ busy ? '处理中…' : running ? '停止服务' : '启动服务' }}
          </button>
        </div>
      </section>

      <section class="card section">
        <div class="section-head">
          <div>
            <h2>网络</h2>
            <p>改端口或监听范围会自动重启服务</p>
          </div>
          <span v-if="saving" class="hint">保存中…</span>
        </div>

        <div class="field">
          <label>端口</label>
          <input
            class="input port"
            :value="form.port"
            inputmode="numeric"
            maxlength="5"
            placeholder="8080"
            @input="onPortInput"
          />
          <span v-if="portError" class="err-text">{{ portError }}</span>
          <span v-else class="hint">范围 1024~65535。如果提示端口被占用，换一个再试。</span>
        </div>

        <div class="field">
          <label>监听范围</label>
          <div class="segmented">
            <button type="button" :class="{ on: !form.bindLan }" @click="form.bindLan = false">仅本机</button>
            <button type="button" :class="{ on: form.bindLan }" @click="form.bindLan = true">局域网</button>
          </div>
          <span class="hint">「局域网」允许同一网段的手机和其他电脑访问；「仅本机」只给自己这台电脑用。</span>
        </div>
      </section>

      <section class="card section">
        <div class="section-head">
          <div>
            <h2>日志</h2>
            <p>访问记录按设定的天数保留</p>
          </div>
        </div>

        <div class="line">
          <div class="line-text">
            <div class="label">记录访问日志</div>
            <div class="hint">记录 IP、动作和文件名。</div>
          </div>
          <Toggle v-model="form.accessLog" />
        </div>

        <div class="line">
          <div class="line-text">
            <div class="label">日志保留天数</div>
            <div class="hint">运行日志和访问日志都按这个天数保留，超期自动删除（1~365 天）。</div>
          </div>
          <div class="retention">
            <input class="input" type="number" min="1" max="365" v-model.number="form.logRetentionDays" />
            <span class="hint">天</span>
          </div>
        </div>
        <span v-if="retentionError" class="err-text">{{ retentionError }}</span>
      </section>

      <section class="card section">
        <div class="section-head">
          <div>
            <h2>数据</h2>
            <p>配置、日志和临时文件都在这里</p>
          </div>
        </div>
        <div class="line">
          <div class="line-text">
            <div class="label">数据目录</div>
            <div class="value mono ellipsis" :title="app.dataDir">{{ app.dataDir || '—' }}</div>
          </div>
          <button class="btn btn-sm" @click="openData">打开</button>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onUnmounted, reactive, ref, watch } from 'vue'
import { Play, Square } from '@lucide/vue'

import { api, type Settings } from '../api'
import type { AppErr } from '../api/client'
import PageTitle from '../components/PageTitle.vue'
import Toggle from '../components/Toggle.vue'
import { app, applyService, refreshStats, toast } from '../store/app'

const form = reactive({
  port: '8080',
  bindLan: true,
  autoStart: false,
  launchAtLogin: false,
  closeToTray: false,
  accessLog: true,
  logRetentionDays: 14,
})

const portError = ref('')
const retentionError = ref('')
const saving = ref(false)
const busy = ref(false)
const running = computed(() => app.service?.running ?? false)
const urls = computed(() => app.service?.urls ?? [])

let suppress = 0
let timer: number | undefined
let pending = false

function applySettings(settings: Settings) {
  suppress += 1
  form.port = String(settings.port)
  form.bindLan = settings.bindLan
  form.autoStart = settings.autoStart
  form.launchAtLogin = settings.launchAtLogin
  form.closeToTray = settings.closeToTray ?? false
  form.accessLog = settings.accessLog
  form.logRetentionDays = settings.logRetentionDays
  window.setTimeout(() => {
    suppress -= 1
  }, 0)
}

watch(
  () => app.settings,
  (settings) => {
    if (!settings) return
    applySettings(settings)
  },
  { immediate: true },
)

watch(
  form,
  () => {
    if (suppress > 0) return
    window.clearTimeout(timer)
    timer = window.setTimeout(() => void save(), 600)
  },
  { deep: true },
)

// 这个开关决定「点关闭还退不退出」，改完立刻生效，别让 600ms 的防抖把关窗口的操作漏掉。
watch(
  () => form.closeToTray,
  () => {
    if (suppress > 0) return
    window.clearTimeout(timer)
    void save()
  },
)

function onPortInput(event: Event) {
  const input = event.target as HTMLInputElement
  const cleaned = input.value.replace(/\D/g, '').slice(0, 5)
  form.port = cleaned
  input.value = cleaned
}

async function save() {
  if (!app.settings) return
  if (saving.value) {
    pending = true
    return
  }
  const port = Number(form.port)
  if (!Number.isInteger(port) || port < 1024 || port > 65535) {
    portError.value = '端口需在 1024~65535 之间'
    return
  }
  portError.value = ''
  const retention = Number(form.logRetentionDays)
  if (!Number.isInteger(retention) || retention < 1 || retention > 365) {
    retentionError.value = '保留天数需在 1~365 之间'
    return
  }
  retentionError.value = ''
  const previous = app.service
  const next: Settings = {
    ...app.settings,
    port,
    bindLan: form.bindLan,
    autoStart: form.autoStart,
    launchAtLogin: form.launchAtLogin,
    closeToTray: form.closeToTray,
    accessLog: form.accessLog,
    logRetentionDays: retention,
  }
  saving.value = true
  try {
    const info = await api.saveSettings(next)
    app.settings = next
    applyService(info)
    void refreshStats()
    const restarted = previous?.running && (previous.port !== info.port || previous.bindLan !== info.bindLan)
    toast(restarted ? `设置已保存，服务已在 ${info.port} 端口重启` : '设置已保存', 'ok')
  } catch (e) {
    toast((e as AppErr).message, 'bad')
    // 保存失败（例如端口被占用后回退）时，把界面恢复到真正生效的配置。
    if (app.settings) applySettings(app.settings)
  } finally {
    saving.value = false
    if (pending) {
      pending = false
      window.clearTimeout(timer)
      timer = window.setTimeout(() => void save(), 0)
    }
  }
}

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

async function openData() {
  if (!app.dataDir) return
  try {
    await api.openPath(app.dataDir)
  } catch (e) {
    toast((e as AppErr).message, 'bad')
  }
}

onUnmounted(() => {
  window.clearTimeout(timer)
  pending = false
})
</script>

<style scoped>
.stack {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.section {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.section-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.section-head h2 {
  font-size: 14px;
  font-weight: 600;
}

.section-head p {
  margin-top: 3px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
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
}

.value {
  margin-top: 3px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
}

.mono {
  font-family: var(--font-mono);
}

.port {
  max-width: 160px;
}

.warn-note {
  color: var(--warn);
}

.retention {
  display: flex;
  align-items: center;
  gap: 6px;
}

.retention .input {
  width: 100px;
  text-align: right;
}
</style>
