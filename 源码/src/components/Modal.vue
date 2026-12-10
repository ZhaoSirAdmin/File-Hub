<template>
  <Teleport to="body">
    <div v-if="open" class="overlay" @click.self="$emit('close')">
      <div class="dialog" role="dialog" aria-modal="true">
        <div class="dialog-head">
          <span class="title">{{ title }}</span>
          <button class="icon-btn" type="button" aria-label="关闭" @click="$emit('close')">
            <X :size="16" />
          </button>
        </div>
        <div class="dialog-body">
          <slot />
        </div>
        <div class="dialog-foot">
          <slot name="foot" />
        </div>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { X } from '@lucide/vue'

defineProps<{ open: boolean; title: string }>()
defineEmits<{ close: [] }>()
</script>
