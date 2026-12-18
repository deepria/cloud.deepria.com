<script setup lang="ts">
withDefaults(defineProps<{ label: string; name?: string }>(), { name: "menu" });
const paths: Record<string, string> = {
  menu: "M4 6h16M4 12h16M4 18h16",
  code: "m8 8-4 4 4 4m8-8 4 4-4 4m-2-11-4 18",
  upload: "M12 16V4m-5 5 5-5 5 5M4 16v4h16v-4",
  sort: "M8 4v16m-4-4 4 4 4-4M16 20V4m-4 4 4-4 4 4",
  close: "m6 6 12 12M6 18 18 6",
  transfer: "M8 4v16m-4-4 4 4 4-4M16 20V4m-4 4 4-4 4 4",
};
</script>
<template>
  <button
    type="button"
    class="icon-button quiet"
    :aria-label="label"
    :title="label"
  >
    <svg
      width="20"
      height="20"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.7"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <path :d="paths[name] ?? paths.menu" />
    </svg>
  </button>
</template>
