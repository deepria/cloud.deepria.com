<script setup lang="ts">
defineProps<{
  label: string;
  busy: boolean;
  conflict: boolean;
  error: string;
}>();
const emit = defineEmits<{ retry: []; resolve: [useBrowser: boolean] }>();
</script>

<template>
  <div v-if="error || conflict" class="preference-sync-status">
    <p role="alert">
      {{ label }} ·
      {{ error || "이 브라우저의 설정과 계정 설정이 서로 다릅니다." }}
    </p>
    <button
      v-if="error"
      type="button"
      class="quiet"
      :disabled="busy"
      @click="emit('retry')"
    >
      다시 불러오기
    </button>
    <template v-else>
      <button
        type="button"
        class="quiet"
        :disabled="busy"
        @click="emit('resolve', false)"
      >
        계정 설정 유지
      </button>
      <button
        type="button"
        class="quiet"
        :disabled="busy"
        @click="emit('resolve', true)"
      >
        이 브라우저 설정으로 교체
      </button>
    </template>
  </div>
</template>
