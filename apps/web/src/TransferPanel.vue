<script setup lang="ts">
import { computed, ref, onBeforeUnmount } from "vue";
import { api, ApiError, type CloudFile } from "./api";
import {
  fingerprint,
  sendUpload,
  savedUploads,
  forgetUpload,
  MAX_FILE_BYTES,
  type SavedUpload,
} from "./fileUploads";
import { formatBytes } from "./storageLimits";
import { folderLabel } from "./fileFolders";
import { useUpdateBlocker } from "./pwa";
import IconButton from "./IconButton.vue";
const props = defineProps<{ userId: string }>();
const emit = defineEmits<{ changed: []; sessionExpired: [] }>();
const open = ref(false),
  file = ref<File>(),
  folder = ref<string | null>(null),
  location = ref("파일 보관함"),
  stage = ref("idle"),
  position = ref(0),
  checked = ref(0),
  error = ref(""),
  record = ref<SavedUpload>(),
  downloads = ref<{ id: string; name: string; path: string }[]>([]),
  busy = ref(false);
let controller: AbortController | undefined,
  timer: ReturnType<typeof setTimeout> | undefined,
  alive = true;
const picker = ref<HTMLInputElement>();
const status = computed(
  () =>
    ({
      idle: "업로드 준비",
      fingerprint: "파일 확인 중",
      uploading: "업로드 중",
      paused: "일시정지",
      verifying: "서버 검증 중",
      ready: "업로드 완료",
      error: "업로드 중단",
    })[stage.value] ?? stage.value,
);
const working = computed(() => busy.value || stage.value === "verifying");
useUpdateBlocker("파일 업로드·검증", working);
function report(e: unknown) {
  error.value = e instanceof Error ? e.message : "전송을 확인할 수 없습니다.";
  if (e instanceof ApiError && e.status === 401) emit("sessionExpired");
}
function select(target: string | null, path: string) {
  if (working.value) {
    open.value = true;
    return;
  }
  folder.value = target;
  location.value = path;
  picker.value?.click();
}
function choose(event: Event) {
  const input = event.target as HTMLInputElement,
    value = input.files?.[0];
  input.value = "";
  if (!value) return;
  open.value = true;
  error.value = "";
  if (
    value.size > MAX_FILE_BYTES ||
    !value.name.trim() ||
    value.name.length > 255 ||
    /[/\\]/.test(value.name) ||
    [...value.name].some((c) => c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127)
  ) {
    error.value =
      "파일 이름 또는 크기를 확인해 주세요. 파일당 최대 10 GiB입니다.";
    return;
  }
  file.value = value;
  record.value = undefined;
  stage.value = "idle";
  position.value = 0;
  checked.value = 0;
}
async function verify(id: string) {
  try {
    const value = await api.file(id);
    if (!alive) return;
    if (value.status === "ready") {
      stage.value = "ready";
      if (record.value) forgetUpload(props.userId, record.value.key);
      emit("changed");
    } else if (value.status === "failed") {
      stage.value = "error";
      error.value =
        "서버 검증에 실패했습니다. 파일 목록에서 상태를 확인해 주세요.";
      emit("changed");
    } else timer = setTimeout(() => void verify(id), 4000);
  } catch (e) {
    if (!alive) return;
    report(e);
    if (e instanceof ApiError && [401, 403, 404].includes(e.status)) {
      stage.value = "error";
      emit("changed");
      return;
    }
    timer = setTimeout(() => void verify(id), 6000);
  }
}
async function start() {
  if (!file.value || busy.value || stage.value === "verifying") return;
  const selected = file.value;
  busy.value = true;
  error.value = "";
  controller = new AbortController();
  const signal = controller.signal;
  try {
    if (!record.value) {
      stage.value = "fingerprint";
      const identity = await fingerprint(
        selected,
        signal,
        (n) => (checked.value = n),
      );
      record.value = savedUploads(props.userId).find(
        (r) =>
          r.name === selected.name &&
          r.size === selected.size &&
          r.fingerprint === identity,
      ) ?? {
        key: crypto.randomUUID(),
        fingerprint: identity,
        name: selected.name,
        size: selected.size,
        folderId: folder.value,
      };
    }
    if ((record.value.folderId ?? null) !== folder.value) {
      const metadata = await api.folders();
      if (!alive) return;
      folder.value = record.value.folderId ?? null;
      location.value = folderLabel(metadata.items, folder.value);
    }
    stage.value = "uploading";
    const id = await sendUpload(
      props.userId,
      selected,
      record.value,
      signal,
      (n) => (position.value = n),
    );
    if (!alive) return;
    stage.value = "verifying";
    emit("changed");
    void verify(id);
  } catch (e) {
    if (!alive) return;
    stage.value = signal.aborted ? "paused" : "error";
    if (!signal.aborted) report(e);
  } finally {
    if (alive) {
      busy.value = false;
      emit("changed");
    }
  }
}
function download(value: CloudFile, path: string) {
  const anchor = document.createElement("a");
  anchor.href = `/api/files/${encodeURIComponent(value.id)}/content`;
  anchor.download = value.original_name;
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  downloads.value = [
    { id: crypto.randomUUID(), name: value.original_name, path },
    ...downloads.value,
  ].slice(0, 10);
  open.value = true;
}
function beforeUnload(event: BeforeUnloadEvent) {
  if (working.value) event.preventDefault();
}
window.addEventListener("beforeunload", beforeUnload);
onBeforeUnmount(() => {
  alive = false;
  controller?.abort();
  clearTimeout(timer);
  window.removeEventListener("beforeunload", beforeUnload);
});
defineExpose({
  select,
  download,
  toggle: () => (open.value = !open.value),
  working,
});
</script>
<template>
  <input
    ref="picker"
    class="visually-hidden"
    type="file"
    aria-label="업로드할 파일 선택"
    @change="choose"
  />
  <aside v-if="open" class="transfer-window" aria-label="전송 진행">
    <header class="overlay-heading">
      <h2>전송 진행</h2>
      <IconButton name="close" label="전송 창 접기" @click="open = false" />
    </header>
    <p v-if="error" class="admin-error" role="alert">{{ error }}</p>
    <section v-if="file" class="transfer-entry">
      <strong>{{ file.name }}</strong>
      <p class="muted">↑ {{ status }} · {{ location }}</p>
      <progress
        :value="stage === 'fingerprint' ? checked : position"
        :max="file.size || 1"
        :aria-label="status"
      />
      <p class="muted">
        {{ formatBytes(position) }} / {{ formatBytes(file.size) }}
      </p>
      <div class="toolbar">
        <button v-if="busy" class="quiet" @click="controller?.abort()">
          일시정지</button
        ><button
          v-else-if="!['ready', 'verifying'].includes(stage)"
          @click="start"
        >
          {{
            stage === "idle"
              ? "업로드 시작"
              : stage === "paused"
                ? "이어 올리기"
                : "업로드 다시 시도"
          }}
        </button>
      </div>
      <p v-if="stage === 'verifying'" class="muted">
        파일을 모두 보냈습니다. 서버 검증을 통과하면 다운로드할 수 있습니다.
      </p>
    </section>
    <section v-for="item in downloads" :key="item.id" class="transfer-entry">
      <strong>{{ item.name }}</strong>
      <p class="muted">↓ 브라우저에 다운로드 요청함</p>
      <p class="muted">{{ item.path }}</p>
    </section>
    <p v-if="!file && !downloads.length" class="muted">
      업로드할 파일을 선택하거나 목록에서 다운로드하세요.
    </p>
    <p v-if="downloads.length" class="compact-note muted">
      브라우저의 다운로드 목록에서 진행 상황과 저장 결과를 확인하세요.
    </p>
    <p
      v-if="file && !['ready', 'verifying'].includes(stage)"
      class="compact-note muted"
    >
      다른 화면으로 이동하면 업로드가 중단됩니다. 이 브라우저에서 같은 파일을
      다시 선택하면 이어 올릴 수 있습니다.
    </p>
  </aside>
</template>
