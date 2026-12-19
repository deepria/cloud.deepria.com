<script setup lang="ts">
import { Download } from "@lucide/vue";
import { pwa, checkUpdate, installApp } from "./pwa";
</script>
<template>
  <details class="pwa-help">
    <summary title="앱 설치·업데이트" aria-label="앱 설치·업데이트">
      <Download aria-hidden="true" :size="19" />
    </summary>
    <div class="install-options">
      <p v-if="pwa.installed">앱 창으로 실행 중입니다.</p>
      <template v-else>
        <button
          v-if="pwa.installAvailable"
          :disabled="pwa.updating"
          @click="installApp"
        >
          앱 설치
        </button>
        <p>
          iPhone·iPad에서는 Safari의 공유 메뉴 → 홈 화면에 추가를 선택하세요.
          Android·컴퓨터에서는 브라우저 메뉴의 앱 설치 또는 홈 화면에 추가를
          이용하세요. 메뉴 이름은 브라우저마다 다를 수 있습니다.
        </p>
      </template>
      <p>
        메모·할 일·파일은 온라인에서 사용합니다. 오프라인 입력은 서버에 저장된
        것으로 표시하지 않습니다.
      </p>
      <button
        v-if="pwa.ready"
        class="quiet"
        :disabled="!pwa.online || pwa.checking || pwa.updating"
        @click="checkUpdate(true)"
      >
        {{ pwa.checking ? "확인 중…" : "업데이트 확인" }}
      </button>
      <p v-if="pwa.message" role="status">{{ pwa.message }}</p>
    </div>
  </details>
</template>
