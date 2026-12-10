<template>
  <Modal :open="open" :title="title" @close="$emit('close')">
    <p class="message">{{ message }}</p>
    <template #foot>
      <button class="btn" type="button" @click="$emit('close')">取消</button>
      <button class="btn" :class="danger ? 'btn-danger' : 'btn-primary'" type="button" @click="$emit('confirm')">
        {{ okText }}
      </button>
    </template>
  </Modal>
</template>

<script setup lang="ts">
import Modal from './Modal.vue'

withDefaults(
  defineProps<{
    open: boolean
    title: string
    message: string
    okText?: string
    danger?: boolean
  }>(),
  { okText: '确定', danger: false },
)

defineEmits<{ close: []; confirm: [] }>()
</script>

<style scoped>
.message {
  font-size: var(--fs);
  color: var(--text-sub);
  line-height: 1.7;
}
</style>
