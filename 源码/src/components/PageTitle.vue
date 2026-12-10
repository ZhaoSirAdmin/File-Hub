<template>
  <header class="page-title">
    <div class="text">
      <h1>{{ title }}</h1>
      <p v-if="sub">{{ sub }}</p>
    </div>
    <div class="actions">
      <slot />
    </div>
  </header>
</template>

<script setup lang="ts">
defineProps<{ title: string; sub?: string }>()
</script>

<style scoped>
.page-title {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
  padding: 20px 0 14px;
}

h1 {
  font-size: 18px;
  font-weight: 600;
}

p {
  margin-top: 4px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
</style>
