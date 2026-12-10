<template>
  <div>
    <PageTitle title="关于" sub="传输助手 · 局域网文件共享" />

    <section class="card intro">
      <div class="logo">传</div>
      <div class="intro-text">
        <h2>{{ app.appName }}</h2>
        <p>把一个文件夹变成可访问的网址，手机、平板和其他电脑打开浏览器就能取文件。</p>
        <div class="meta">版本 v{{ app.version || '0.1.0' }} · Windows 10 / 11 · 单机运行，不经过外网</div>
      </div>
    </section>

    <div class="cols">
      <section class="card block">
        <h3>能做什么</h3>
        <ul>
          <li><Check :size="14" />多个共享目录，每个单独设只读 / 可写和访问密码，密码随时可取消</li>
          <li><Check :size="14" />浏览器里浏览、下载、多选打包成 zip</li>
          <li><Check :size="14" />可写目录支持上传、新建文件夹、重命名、删除</li>
          <li><Check :size="14" />同步文件夹：把对方共享的目录放到本机桌面，增删自动同步</li>
          <li><Check :size="14" />删除的文件进 Windows 回收站，可以找回</li>
          <li><Check :size="14" />可设「随程序启动服务」和「开机自动启动」</li>
          <li><Check :size="14" />二维码扫描进入，访问日志可查</li>
        </ul>
      </section>

      <section class="card block">
        <h3>怎么用</h3>
        <ol>
          <li><span class="num">1</span>在「共享目录」里添加要分享的文件夹</li>
          <li><span class="num">2</span>第一次点「启动服务」；想自动开启可在设置 → 启动里设置</li>
          <li><span class="num">3</span>把显示的地址发给别人，或让人扫二维码</li>
          <li><span class="num">4</span>对方用浏览器打开，就能浏览和下载</li>
        </ol>
      </section>
    </div>

    <section class="card block notes">
      <h3>几点说明</h3>
      <ul>
        <li><Shield :size="14" />只在局域网内使用，不要把端口映射到公网。</li>
        <li><Shield :size="14" />第一次启动服务时，Windows 会弹防火墙提示，请勾选「专用网络」并允许。</li>
        <li><Shield :size="14" />访问密码保存在本机配置文件里，用于挡住同一局域网内的其他人，不是网银级别的加密。</li>
        <li><Shield :size="14" />数据目录：<span class="mono">{{ app.dataDir || '—' }}</span></li>
      </ul>
    </section>
  </div>
</template>

<script setup lang="ts">
import { Check, Shield } from '@lucide/vue'

import PageTitle from '../components/PageTitle.vue'
import { app } from '../store/app'
</script>

<style scoped>
.intro {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 20px;
}

.logo {
  width: 56px;
  height: 56px;
  flex: none;
  border-radius: var(--radius-card);
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 22px;
  font-weight: 700;
  display: flex;
  align-items: center;
  justify-content: center;
}

.intro-text {
  min-width: 0;
}

.intro-text h2 {
  font-size: 17px;
  font-weight: 600;
}

.intro-text p {
  margin-top: 4px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  line-height: 1.7;
}

.meta {
  margin-top: 6px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.cols {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
  margin-top: 12px;
}

.block {
  padding: 16px;
}

.block h3 {
  font-size: 14px;
  font-weight: 600;
  margin-bottom: 10px;
}

.block ul,
.block ol {
  margin: 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.block li {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  line-height: 1.6;
}

.block li :deep(svg) {
  flex: none;
  margin-top: 3px;
  color: var(--ok);
}

.notes {
  margin-top: 12px;
}

.notes li :deep(svg) {
  color: var(--warn);
}

.num {
  width: 18px;
  height: 18px;
  flex: none;
  border-radius: var(--radius-pill);
  background: var(--card-hi);
  color: var(--text-sub);
  font-size: 11px;
  display: flex;
  align-items: center;
  justify-content: center;
  margin-top: 1px;
}

.mono {
  font-family: var(--font-mono);
  word-break: break-all;
  user-select: text;
}

@media (max-width: 1000px) {
  .cols {
    grid-template-columns: 1fr;
  }
}
</style>
