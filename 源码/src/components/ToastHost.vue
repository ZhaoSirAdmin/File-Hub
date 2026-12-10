<template>
  <div class="toast-host">
    <TransitionGroup name="toast">
      <div v-for="item in toasts" :key="item.id" class="toast" :class="item.kind">{{ item.text }}</div>
    </TransitionGroup>
  </div>
</template>

<script setup lang="ts">
import { toasts } from '../store/app'
</script>

<style scoped>
.toast-host {
  position: fixed;
  right: 18px;
  bottom: 18px;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 8px;
  z-index: 200;
  pointer-events: none;
}

.toast {
  max-width: 340px;
  padding: 9px 13px;
  border-radius: var(--radius-ctl);
  border: 1px solid var(--border-hi);
  background: var(--card);
  color: var(--text);
  font-size: var(--fs-sm);
  box-shadow: 0 12px 28px var(--shadow);
}

.toast.ok {
  border-color: var(--ok);
}

.toast.bad {
  border-color: var(--danger);
}

.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.18s, transform 0.18s;
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(6px);
}
</style>
