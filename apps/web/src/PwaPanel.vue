<script setup lang="ts">
import { pwa, updateBlockers, applyUpdate } from './pwa'
</script>
<template>
  <aside class="pwa-panel" aria-label="앱 설치와 연결 상태">
    <p v-if="!pwa.online" class="pwa-offline" role="status">오프라인입니다. 서버 저장·파일 전송을 완료할 수 없습니다. 현재 입력을 유지하고 연결 후 다시 시도해주세요.</p>
    <div v-if="pwa.waiting || pwa.updating" class="pwa-update" role="status">
      <strong>{{ pwa.updating ? '새 버전을 적용하고 있습니다…' : '새 버전을 사용할 수 있습니다.' }}</strong>
      <p>업데이트하면 이 창이 새로고침됩니다. 다른 창은 자동으로 새로고침하지 않습니다.</p>
      <p v-if="updateBlockers.length">먼저 {{ updateBlockers.join(' · ') }} 작업을 저장·완료하거나 취소해주세요.</p>
      <button :disabled="!pwa.online || pwa.updating || !!updateBlockers.length" @click="applyUpdate">지금 업데이트</button>
    </div>

    <p v-if="pwa.error" class="admin-error" role="alert">{{ pwa.error }}</p>
  </aside>
</template>
