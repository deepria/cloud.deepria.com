<script setup lang="ts">
import { PanelTop, Columns2 } from "@lucide/vue";
import IconButton from "./IconButton.vue";
import {
  computed,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  shallowReactive,
} from "vue";
import { onBeforeRouteLeave } from "vue-router";
import {
  api,
  ApiError,
  type CloudFile,
  type FilePage,
  type FileSort,
  type FolderAction,
  type FolderSnapshot,
  type StorageUsage,
} from "./api";
import { FolderCommands, folderLabel, nearestFolder } from "./fileFolders";
import { cancelUpload, forgetUpload, savedUploads } from "./fileUploads";
import { formatBytes, formatLimit } from "./storageLimits";
import { useUpdateBlocker } from "./pwa";
import FileExplorer from "./FileExplorer.vue";
import TransferPanel from "./TransferPanel.vue";
import FolderPanel from "./FolderPanel.vue";
import OverlayPanel from "./OverlayPanel.vue";
import { useDelayedLoading } from "./useDelayedLoading";
const props = defineProps<{ user: User }>();
// Imported separately to keep runtime API calls confined to the existing contract.
import type { User } from "./api";
const emit = defineEmits<{ "session-expired": [] }>();
type Pane = {
  folder: string | null;
  sort: FileSort;
  files: CloudFile[];
  cursor: string | null;
  selected: string[];
  loading: boolean;
  error: string;
  sequence: number;
};
const panes = reactive<Pane[]>(
  [0, 1].map(() => ({
    folder: null,
    sort: "newest",
    files: [],
    cursor: null,
    selected: [],
    loading: false,
    error: "",
    sequence: 0,
  })),
);
const moveMode = ref(false);
const visiblePanes = computed(() =>
  moveMode.value ? panes : panes.slice(0, 1),
);
const folders = ref<FolderSnapshot>({ version: 1, items: [] }),
  storage = ref<StorageUsage>(),
  storageFailed = ref(false),
  error = ref(""),
  notice = ref(""),
  running = ref(false),
  management = ref<number | null>(null),
  folderDraft = ref(false);
const initialized = ref(false);
const firstLoad = ref(true);
const showSkeleton = useDelayedLoading(firstLoad);
const transfers = ref<InstanceType<typeof TransferPanel>>();
const commands = shallowReactive(new FolderCommands(api.folderAction));
const queue = ref<{ file: CloudFile; target: string | null }[]>([]),
  moved = ref(0);
const blocked = computed(
  () => running.value || !!commands.pending || queue.value.length > 0,
);
useUpdateBlocker(
  "파일 이동·폴더 관리",
  computed(() => blocked.value || folderDraft.value),
);
let alive = true,
  storageSequence = 0,
  timer: ReturnType<typeof setTimeout> | undefined,
  drag: { source: number; ids: string[]; folder: string | null } | null = null;
const token = crypto.randomUUID(),
  dragType = "application/x-cloud-file-move";
function setMoveMode(enabled: boolean) {
  if (
    !initialized.value ||
    moveMode.value === enabled ||
    blocked.value ||
    management.value !== null
  )
    return;
  drag = null;
  error.value = "";
  notice.value = "";
  moveMode.value = enabled;
  const other = panes[1]!;
  if (enabled) {
    void load(1);
  } else {
    // Ignore any late response for the hidden pane, retaining its path and sort.
    other.sequence++;
    other.loading = false;
    other.files = [];
    other.selected = [];
    other.cursor = null;
    other.error = "";
  }
}
function checkSession(e: unknown) {
  if (e instanceof ApiError && e.status === 401) emit("session-expired");
}
function report(e: unknown) {
  error.value =
    e instanceof Error ? e.message : "파일 요청을 확인할 수 없습니다.";
  checkSession(e);
}
function updateMetadata(value: FolderSnapshot) {
  if (value.version >= folders.value.version) folders.value = value;
}
async function metadata() {
  const result = await api.folders();
  if (!alive) return;
  const previous = folders.value.items;
  updateMetadata(result);
  panes.forEach((p) => {
    const valid = nearestFolder(previous, folders.value.items, p.folder);
    if (valid !== p.folder) {
      p.folder = valid;
      p.files = [];
      p.selected = [];
      p.cursor = null;
    }
  });
}
function applyPage(pane: Pane, page: FilePage, more: boolean) {
  pane.files = more
    ? [
        ...pane.files,
        ...page.items.filter(
          (file) => !pane.files.some((old) => old.id === file.id),
        ),
      ]
    : page.items;
  pane.cursor = page.next_cursor;
  pane.selected = pane.selected.filter((id) =>
    pane.files.some((file) => file.id === id),
  );
}
function reportList(pane: Pane, e: unknown) {
  pane.error =
    e instanceof Error ? e.message : "목록을 불러오지 못했습니다.";
  checkSession(e);
}
async function load(side: number, more = false) {
  const pane = panes[side]!;
  if (more && pane.loading) return;
  const sequence = ++pane.sequence,
    folder = pane.folder,
    sort = pane.sort;
  pane.loading = true;
  pane.error = "";
  try {
    const page = await api.files(more ? pane.cursor : null, folder, sort);
    if (!alive || sequence !== pane.sequence) return;
    applyPage(pane, page, more);
  } catch (e) {
    if (alive && sequence === pane.sequence) reportList(pane, e);
  } finally {
    if (alive && sequence === pane.sequence) pane.loading = false;
  }
}
async function loadInitial() {
  const pane = panes[0]!;
  pane.loading = true;
  pane.error = "";
  try {
    // The initial basic pane is always the root, with no path to validate.
    const [snapshot, page] = await Promise.all([
      api.folders(),
      api.files(null, null),
    ]);
    if (!alive) return;
    updateMetadata(snapshot);
    applyPage(pane, page, false);
    initialized.value = true;
  } catch (e) {
    if (alive) reportList(pane, e);
  } finally {
    pane.loading = false;
    firstLoad.value = false;
  }
}
async function refreshStorage() {
  const sequence = ++storageSequence;
  try {
    const usage = await api.storageUsage();
    if (!alive || sequence !== storageSequence) return;
    storage.value = usage;
    storageFailed.value = false;
  } catch (e) {
    if (!alive || sequence !== storageSequence) return;
    storageFailed.value = true;
    checkSession(e);
  }
}
async function refresh() {
  if (!initialized.value && panes[0]!.loading) return;
  void refreshStorage();
  if (!initialized.value) {
    await loadInitial();
    return;
  }
  try {
    await metadata();
    if (!alive) return;
    await Promise.all(visiblePanes.value.map((_, side) => load(side)));
  } catch (e) {
    if (alive) report(e);
  }
}
function navigate(side: number, folder: string | null) {
  if (blocked.value) return;
  const pane = panes[side]!;
  pane.folder = folder;
  pane.selected = [];
  pane.files = [];
  pane.cursor = null;
  void load(side);
}
function sort(side: number, value: FileSort) {
  panes[side]!.sort = value;
  panes[side]!.cursor = null;
  panes[side]!.files = [];
  void load(side);
}
async function destinationNames(folder: string | null) {
  const names = new Set<string>();
  let cursor: string | null = null;
  const seen = new Set<string>();
  do {
    const page = await api.files(cursor, folder);
    page.items.forEach((f) => names.add(f.original_name));
    cursor = page.next_cursor;
    if (cursor) {
      if (seen.has(cursor) || seen.size >= 1000)
        throw new Error(
          "대상 폴더의 파일 목록을 모두 확인하지 못했습니다. 다른 폴더를 선택해 주세요.",
        );
      seen.add(cursor);
    }
  } while (cursor);
  return names;
}
async function move(side: number, ids = panes[side]!.selected) {
  if (
    !moveMode.value ||
    blocked.value ||
    panes.some((p) => p.loading || p.error)
  )
    return;
  const source = panes[side]!,
    target = panes[1 - side]!.folder;
  if (source.folder === target) {
    error.value =
      "두 창에 같은 폴더가 열려 있습니다. 반대편 창에서 이동할 폴더를 여세요.";
    return;
  }
  const selected = source.files.filter((f) => ids.includes(f.id));
  if (!selected.length || selected.some((f) => f.status === "deleting")) {
    error.value = "이동할 파일의 상태를 확인해 주세요.";
    return;
  }
  running.value = true;
  error.value = "";
  notice.value = "";
  try {
    const names = await destinationNames(target);
    if (
      selected.some((f) => names.has(f.original_name)) ||
      new Set(selected.map((f) => f.original_name)).size !== selected.length
    )
      throw new Error(
        "같은 이름의 파일이 있습니다. 덮어쓰지 않았습니다. 파일을 나누거나 다른 위치를 선택해 주세요.",
      );
    await metadata();
    queue.value = selected.map((file) => ({ file: { ...file }, target }));
    moved.value = 0;
    await drain();
  } catch (e) {
    report(e);
  } finally {
    running.value = false;
  }
}
async function drain() {
  while (alive && queue.value.length) {
    const next = queue.value[0]!;
    const snapshot = commands.pending
      ? await commands.retry()
      : await commands.start(
          {
            type: "move_file",
            id: next.file.id,
            from_folder_id: next.file.folder_id,
            folder_id: next.target,
          },
          folders.value.version,
        );
    if (!alive) return;
    updateMetadata(snapshot);
    queue.value = queue.value.slice(1);
    moved.value++;
    for (const pane of panes)
      pane.selected = pane.selected.filter((id) => id !== next.file.id);
    notice.value = `${moved.value}개 파일 위치를 변경했습니다.`;
  }
  if (alive) await refresh();
}
async function retry() {
  if (running.value) return;
  running.value = true;
  error.value = "";
  try {
    await drain();
  } catch (e) {
    report(e);
  } finally {
    running.value = false;
    await refresh();
  }
}
function stopQueue() {
  if (commands.pending || running.value) return;
  queue.value = [];
  notice.value = `${moved.value}개 이동 후 남은 작업을 중단했습니다.`;
  void refresh();
}
function startDrag(side: number, file: CloudFile, event: DragEvent) {
  if (
    !moveMode.value ||
    blocked.value ||
    panes[side]!.loading ||
    !event.dataTransfer
  ) {
    event.preventDefault();
    return;
  }
  const pane = panes[side]!;
  if (!pane.selected.includes(file.id)) pane.selected = [file.id];
  drag = { source: side, ids: [...pane.selected], folder: pane.folder };
  event.dataTransfer.effectAllowed = "move";
  event.dataTransfer.setData(dragType, token);
}
function drop(side: number, event: DragEvent) {
  const payload = drag;
  drag = null;
  if (
    !moveMode.value ||
    !payload ||
    payload.source === side ||
    event.dataTransfer?.getData(dragType) !== token
  )
    return;
  if (payload.folder !== panes[payload.source]!.folder) {
    error.value = "시작 경로가 바뀌었습니다. 다시 선택해 주세요.";
    return;
  }
  void move(payload.source, payload.ids);
}
async function runFolder(action: FolderAction, version: number) {
  if (blocked.value) return false;
  running.value = true;
  error.value = "";
  try {
    const value = await commands.start(action, version);
    if (!alive) return false;
    updateMetadata(value);
    notice.value = "폴더 변경을 저장했습니다.";
    await refresh();
    return true;
  } catch (e) {
    report(e);
    return false;
  } finally {
    running.value = false;
  }
}
async function retryFolder() {
  if (running.value) return;
  running.value = true;
  try {
    updateMetadata(await commands.retry());
    await refresh();
    notice.value = "폴더 요청 결과를 확인했습니다.";
  } catch (e) {
    report(e);
  } finally {
    running.value = false;
  }
}
function download(side: number) {
  const pane = panes[side]!;
  const selected = pane.files.filter((f) => pane.selected.includes(f.id));
  if (selected.some((f) => f.status !== "ready")) {
    error.value = "사용 가능한 파일만 다운로드할 수 있습니다.";
    return;
  }
  for (const file of selected)
    transfers.value?.download(
      file,
      folderLabel(folders.value.items, pane.folder),
    );
}
async function remove(file: CloudFile) {
  if (blocked.value) return;
  if (
    file.status !== "deleting" &&
    !confirm(
      `“${file.original_name}” 파일을 영구 삭제할까요? 휴지통과 파일 본문 백업이 없어 복구할 수 없습니다.`,
    )
  )
    return;
  running.value = true;
  error.value = "";
  try {
    await api.deleteFile(file.id);
    notice.value =
      "삭제를 요청했습니다. 파일이 삭제되면 저장 공간이 확보됩니다.";
    await refresh();
  } catch (e) {
    report(e);
  } finally {
    running.value = false;
  }
}
async function cancel(file: CloudFile) {
  if (
    blocked.value ||
    !confirm(
      `“${file.original_name}” 업로드를 취소하고 전송 데이터를 제거할까요?`,
    )
  )
    return;
  running.value = true;
  try {
    await cancelUpload(file.upload_id, new AbortController().signal);
    for (const record of savedUploads(props.user.id).filter(
      (r) => r.fileId === file.id,
    ))
      forgetUpload(props.user.id, record.key);
    await refresh();
  } catch (e) {
    report(e);
  } finally {
    running.value = false;
  }
}
function closeManagement() {
  if (running.value) {
    error.value = "현재 폴더 작업이 끝난 뒤 닫아 주세요.";
    return;
  }
  if (folderDraft.value && !confirm("저장하지 않은 폴더 입력을 닫을까요?"))
    return;
  folderDraft.value = false;
  management.value = null;
}
function beforeUnload(event: BeforeUnloadEvent) {
  if (blocked.value || folderDraft.value) event.preventDefault();
}
onBeforeRouteLeave(
  () =>
    (!blocked.value && !folderDraft.value) ||
    confirm("확인하지 못한 파일 작업이나 입력이 있습니다. 이 화면을 떠날까요?"),
);
async function poll() {
  if (!alive) return;
  if (
    !blocked.value &&
    visiblePanes.value.some((p) =>
      p.files.some((f) =>
        ["pending", "uploading", "verifying", "deleting"].includes(f.status),
      ),
    )
  )
    await refresh();
  if (alive) timer = setTimeout(poll, 5000);
}
onMounted(async () => {
  window.addEventListener("beforeunload", beforeUnload);
  await refresh();
  if (alive) timer = setTimeout(poll, 5000);
});
onBeforeUnmount(() => {
  alive = false;
  clearTimeout(timer);
  window.removeEventListener("beforeunload", beforeUnload);
});
</script>
<template>
  <main class="dual-file-workspace" aria-label="파일">
    <header class="file-heading">
      <div class="file-modes" role="group" aria-label="파일 모드">
        <button
          type="button"
          class="quiet"
          aria-label="기본 모드"
          :aria-pressed="!moveMode"
          :disabled="blocked"
          @click="setMoveMode(false)"
        >
          <PanelTop :size="16" aria-hidden="true" />기본
        </button>
        <button
          type="button"
          class="quiet"
          aria-label="이동 모드"
          :aria-pressed="moveMode"
          :disabled="blocked || !initialized"
          @click="setMoveMode(true)"
        >
          <Columns2 :size="16" aria-hidden="true" />이동
        </button>
      </div>
      <div class="file-capacity">
        <p v-if="storageFailed" class="muted" role="status">용량 조회 실패</p>
        <p v-else-if="storage" class="muted">
          사용·예약 {{ formatBytes(storage.reserved_bytes) }} /
          {{ formatLimit(storage.storage_limit_bytes) }}
        </p>
      </div>
      <div class="toolbar">
        <IconButton
          name="refresh"
          label="새로고침"
          :disabled="running || (!initialized && panes[0]!.loading)"
          @click="refresh"
        />
        <IconButton name="transfer" label="전송" @click="transfers?.toggle()" />
      </div>
    </header>
    <p v-if="error" class="admin-error" role="alert">{{ error }}</p>
    <p v-if="notice" class="save-notice" role="status">{{ notice }}</p>
    <section
      v-if="!running && (queue.length || commands.pending)"
      class="task-conflict"
    >
      <p v-if="queue.length" role="alert">
        {{ moved }}개 이동 완료.
        {{
          commands.pending
            ? "마지막 파일의 이동 결과를 확인한 뒤 계속할 수 있습니다."
            : "남은 파일을 이동하지 못했습니다."
        }}
      </p>
      <p v-else role="alert">폴더 변경이 반영됐는지 확인하지 못했습니다.</p>
      <button @click="queue.length ? retry() : retryFolder()">
        {{
          !queue.length
            ? "폴더 변경 결과 확인"
            : commands.pending
              ? "결과 확인 후 이동 계속"
              : "남은 파일 다시 이동"
        }}</button
      ><button
        v-if="!commands.pending && queue.length"
        class="quiet"
        @click="stopQueue"
      >
        남은 이동 중단
      </button>
    </section>
    <div class="dual-explorers" :class="{ single: !moveMode }">
      <FileExplorer
        v-for="(pane, side) in visiblePanes"
        :move-mode="moveMode"
        :key="side"
        :label="side === 0 ? 'A 경로' : 'B 경로'"
        :folder="pane.folder"
        :sort="pane.sort"
        :files="pane.files"
        :folders="folders.items"
        :selected="pane.selected"
        :loading="pane.loading"
        :initializing="!initialized"
        :show-skeleton="showSkeleton"
        :error="pane.error"
        :more="!!pane.cursor"
        :busy="blocked || pane.loading || !initialized"
        @navigate="navigate(side, $event)"
        @sort="sort(side, $event)"
        @select="pane.selected = $event"
        @move="move(side)"
        @download="download(side)"
        @upload="
          transfers?.select(
            pane.folder,
            folderLabel(folders.items, pane.folder),
          )
        "
        @manage="management = side"
        @more="load(side, true)"
        @refresh="initialized ? load(side) : refresh()"
        @drag="(file, event) => startDrag(side, file, event)"
        @drop="drop(side, $event)"
        @drag-end="drag = null"
        ><template #actions="{ file }"
          ><div class="file-row-actions">
            <IconButton
              v-if="['pending', 'uploading', 'verifying'].includes(file.status)"
              name="close"
              label="업로드 취소"
              :disabled="blocked || transfers?.working"
              @click="cancel(file)"
            />
            <IconButton
              v-if="['ready', 'failed', 'deleting'].includes(file.status)"
              class="danger"
              :name="file.delete_error ? 'refresh' : 'delete'"
              :label="
                file.status === 'deleting'
                  ? file.delete_error
                    ? '삭제 재시도'
                    : '삭제 중'
                  : '영구 삭제'
              "
              :disabled="
                blocked || (file.status === 'deleting' && !file.delete_error)
              "
              @click="remove(file)"
            /></div></template
      ></FileExplorer>
    </div>
    <p class="compact-note muted">
      <span v-if="moveMode"
        >파일을 반대편 목록으로 끌거나 선택 후 화살표를 눌러 이동하세요. </span
      >여러 파일 다운로드는 브라우저의 허용 설정이 필요할 수 있습니다.
    </p>
    <TransferPanel
      ref="transfers"
      :user-id="user.id"
      @changed="refresh"
      @session-expired="emit('session-expired')"
    /><OverlayPanel
      v-if="management !== null"
      title="폴더 관리"
      side
      @close="closeManagement"
      ><FolderPanel
        :data="folders"
        :current="panes[management]!.folder"
        :busy="blocked"
        :revision="folders.version"
        :descending="false"
        :run="runFolder"
        @navigate="navigate(management!, $event)"
        @editing="folderDraft = $event"
    /></OverlayPanel>
  </main>
</template>
