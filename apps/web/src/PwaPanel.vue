<script setup lang="ts">
import { pwa, updateBlockers, checkUpdate, applyUpdate, installApp } from './pwa'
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
    <details class="pwa-help"><summary>앱 설치·업데이트</summary>
      <p v-if="pwa.installed">앱 창으로 실행 중입니다.</p>
      <template v-else>
        <button v-if="pwa.installAvailable" :disabled="pwa.updating" @click="installApp">앱 설치</button>
        <p>iPhone·iPad에서는 Safari의 공유 메뉴 → 홈 화면에 추가를 선택하세요. Android·컴퓨터에서는 브라우저 메뉴의 앱 설치 또는 홈 화면에 추가를 이용하세요. 메뉴 이름은 브라우저마다 다를 수 있습니다.</p>
      </template>
      <p>메모·할 일·파일은 온라인에서 사용합니다. 오프라인 입력은 서버에 저장된 것으로 표시하지 않습니다.</p>
      <button v-if="pwa.ready" class="quiet" :disabled="!pwa.online || pwa.checking || pwa.updating" @click="checkUpdate(true)">{{ pwa.checking ? '확인 중…' : '업데이트 확인' }}</button>
      <p v-if="pwa.message" role="status">{{ pwa.message }}</p>
    </details>
    <p v-if="pwa.error" class="admin-error" role="alert">{{ pwa.error }}</p>
  </aside>
</template>
