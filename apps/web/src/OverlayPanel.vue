<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref } from "vue";
import IconButton from "./IconButton.vue";
defineProps<{ title: string; side?: boolean }>();
const emit = defineEmits<{ close: [] }>();
const dialog = ref<HTMLDialogElement>();
let previous: HTMLElement | null = null;
onMounted(() => {
  previous = document.activeElement as HTMLElement;
  dialog.value?.showModal();
});
onBeforeUnmount(() => {
  dialog.value?.close();
  if (previous?.isConnected) previous.focus();
});
</script>
<template>
  <dialog
    ref="dialog"
    class="overlay-panel"
    :class="{ 'overlay-left': side }"
    :aria-label="title"
    @cancel.prevent="emit('close')"
    @click="
      (e) => {
        if (e.target === dialog) emit('close');
      }
    "
  >
    <div class="overlay-inner" @click.stop>
      <header class="overlay-heading">
        <h2>{{ title }}</h2>
        <IconButton label="닫기" name="close" @click="emit('close')" />
      </header>
      <slot />
    </div>
  </dialog>
</template>
