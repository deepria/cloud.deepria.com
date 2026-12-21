<script setup lang="ts">
import { computed, ref } from "vue";
import type { CloudFile, FileFolder, FileSort } from "./api";
import { fileSorts, folderTrail } from "./fileFolders";
import { formatBytes } from "./storageLimits";
import { FileText, Folder } from "@lucide/vue";
import IconButton from "./IconButton.vue";
const props = defineProps<{
  label: string;
  moveMode: boolean;
  folder: string | null;
  sort: FileSort;
  files: CloudFile[];
  folders: FileFolder[];
  selected: string[];
  loading: boolean;
  initializing?: boolean;
  showSkeleton?: boolean;
  error: string;
  more: boolean;
  busy: boolean;
}>();
const emit = defineEmits<{
  navigate: [id: string | null];
  sort: [sort: FileSort];
  select: [ids: string[]];
  move: [];
  download: [];
  upload: [];
  manage: [];
  more: [];
  refresh: [];
  drag: [file: CloudFile, event: DragEvent];
  drop: [event: DragEvent];
  dragEnd: [];
}>();
const tree = ref(false),
  sorting = ref(false),
  over = ref(false);
const trail = computed(() => folderTrail(props.folders, props.folder));
const children = computed(() =>
  props.folders
    .filter((f) => f.parent_id === props.folder)
    .sort((a, b) => a.name.localeCompare(b.name, "ko")),
);
const all = computed(
  () =>
    props.files.length > 0 &&
    props.files.every((f) => props.selected.includes(f.id)),
);
const states: Record<string, string> = {
  pending: "대기",
  uploading: "업로드·재개 대기",
  verifying: "검증 중",
  ready: "사용 가능",
  failed: "검증 실패",
  deleting: "삭제 중",
};
function toggle(file: CloudFile) {
  emit(
    "select",
    props.selected.includes(file.id)
      ? props.selected.filter((id) => id !== file.id)
      : [...props.selected, file.id],
  );
}
function leave(event: DragEvent) {
  if (
    !(event.currentTarget as HTMLElement).contains(
      event.relatedTarget as Node | null,
    )
  )
    over.value = false;
}
function go(id: string | null) {
  tree.value = false;
  emit("navigate", id);
}
</script>
<template>
  <section
    class="dual-pane"
    :aria-label="moveMode ? label : '파일 목록'"
    @keydown.esc="
      tree = false;
      sorting = false;
    "
  >
    <header class="pane-header">
      <span class="muted">{{ moveMode ? label : "" }}</span>
      <div class="toolbar">
        <IconButton
          label="폴더 트리"
          :disabled="initializing"
          :aria-expanded="tree"
          @click="
            tree = !tree;
            sorting = false;
          "
        /><IconButton
          label="현재 폴더에 업로드"
          name="upload"
          :disabled="initializing"
          @click="emit('upload')"
        /><IconButton
          label="파일 정렬"
          name="sort"
          :disabled="initializing"
          :aria-expanded="sorting"
          @click="
            sorting = !sorting;
            tree = false;
          "
        />
      </div>
    </header>
    <nav
      class="pane-path"
      :aria-label="moveMode ? label + ' 탐색' : '현재 경로'"
    >
      <button class="quiet" :disabled="busy" @click="go(null)">
        파일 보관함</button
      ><template v-for="item in trail" :key="item.id"
        ><span>/</span
        ><button class="quiet" :disabled="busy" @click="go(item.id)">
          {{ item.name }}
        </button></template
      >
    </nav>
    <div v-if="sorting" class="sort-popover">
      <button
        v-for="option in fileSorts"
        :key="option.value"
        class="quiet"
        :aria-pressed="sort === option.value"
        :disabled="busy"
        @click="
          emit('sort', option.value);
          sorting = false;
        "
      >
        {{ option.label }}
      </button>
    </div>
    <aside v-if="tree" class="file-tree-overlay" aria-label="폴더 트리">
      <header class="overlay-heading">
        <h2>폴더 탐색</h2>
        <IconButton name="close" label="트리 닫기" @click="tree = false" />
      </header>
      <button class="quiet" @click="go(null)">파일 보관함</button
      ><button
        v-for="item in folders"
        :key="item.id"
        class="quiet tree-folder"
        :style="{
          paddingLeft: `${Math.min(folderTrail(folders, item.id).length, 8) * 0.7}rem`,
        }"
        :aria-current="folder === item.id ? 'location' : undefined"
        :disabled="busy"
        @click="go(item.id)"
      >
        {{ item.name }}</button
      ><button
        class="quiet"
        :disabled="busy"
        @click="
          tree = false;
          emit('manage');
        "
      >
        폴더 만들기·이름 변경·삭제
      </button>
    </aside>
    <div
      class="pane-file-list"
      :class="{ 'drop-active': moveMode && over }"
      @dragover.prevent="over = moveMode && !busy"
      @dragleave="leave"
      @drop.prevent="
        over = false;
        if (moveMode && !busy) emit('drop', $event);
      "
    >
      <p v-if="error" role="alert" class="admin-error">
        {{ error }}
        <button class="quiet" @click="emit('refresh')">다시 시도</button>
      </p>
      <p
        v-if="loading"
        role="status"
        :class="initializing || files.length ? 'visually-hidden' : 'muted'"
      >
        목록을 불러오는 중입니다.
      </p>
      <div v-if="showSkeleton" class="workspace-skeleton" aria-hidden="true">
        <div v-for="row in 3" :key="row"></div>
      </div>
      <template v-if="!error && !initializing"
        ><button
          v-if="folder"
          class="quiet folder-list-row"
          :disabled="busy"
          @click="go(trail.at(-1)?.parent_id ?? null)"
        >
          ↖ 상위 폴더</button
        ><button
          v-for="child in children"
          :key="child.id"
          class="quiet folder-list-row"
          :disabled="busy"
          @click="go(child.id)"
        >
          <Folder :size="16" aria-hidden="true" /> {{ child.name }}</button
        ><label class="select-all-files"
          ><input
            type="checkbox"
            :checked="all"
            :disabled="busy || !files.length"
            @change="emit('select', all ? [] : files.map((f) => f.id))"
          />
          현재 목록 전체 선택</label
        >
        <div
          v-for="file in files"
          :key="file.id"
          class="dual-file-row"
          :class="{ selected: selected.includes(file.id) }"
          :draggable="moveMode && !busy && file.status !== 'deleting'"
          @dragstart="
            moveMode ? emit('drag', file, $event) : $event.preventDefault()
          "
          @dragend="emit('dragEnd')"
        >
          <input
            type="checkbox"
            :aria-label="`${file.original_name} 선택`"
            :checked="selected.includes(file.id)"
            :disabled="busy"
            @change="toggle(file)"
          />
          <FileText class="file-glyph" :size="17" aria-hidden="true" />
          <div>
            <strong>{{ file.original_name }}</strong
            ><small
              >{{ formatBytes(file.size_bytes) }} ·
              {{ states[file.status] ?? file.status
              }}{{ file.delete_error ? " · 삭제 지연" : "" }}</small
            >
          </div>
          <slot name="actions" :file="file" />
        </div>
        <p
          v-if="!loading && !files.length && !children.length"
          class="muted files-empty"
        >
          이 폴더는 비어 있습니다.
        </p>
        <button
          v-if="more"
          class="quiet"
          :disabled="loading || busy"
          @click="emit('more')"
        >
          더 보기
        </button></template
      >
    </div>
    <footer class="pane-selection">
      <span class="muted">{{
        selected.length ? `${selected.length}개 선택` : "선택 없음"
      }}</span>
      <div class="toolbar">
        <IconButton
          name="download"
          label="선택 다운로드"
          :disabled="busy || !selected.length"
          @click="emit('download')"
        />
        <IconButton
          v-if="moveMode"
          primary
          class="move-selection"
          :name="label === 'A 경로' ? 'right' : 'left'"
          :label="label === 'A 경로' ? 'B로 이동' : 'A로 이동'"
          :disabled="busy || !selected.length"
          @click="emit('move')"
        />
      </div>
    </footer>
  </section>
</template>
