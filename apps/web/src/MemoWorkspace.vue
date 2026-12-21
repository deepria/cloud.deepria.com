<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import {
  RouterLink,
  onBeforeRouteLeave,
  onBeforeRouteUpdate,
  useRoute,
  useRouter,
} from "vue-router";
import {
  api,
  ApiError,
  type Memo,
  type MemoContent,
  type MemoSummary,
  type User,
} from "./api";
import { useUpdateBlocker } from "./pwa";
import { draftKey, readDraft, writeDraft } from "./drafts";
import OverlayPanel from "./OverlayPanel.vue";
import { Check, Pencil, Plus } from "@lucide/vue";
import IconButton from "./IconButton.vue";
import MarkdownEditor from "./MarkdownEditor.vue";
import SnippetTools from "./SnippetTools.vue";
import { useSnippetPreference } from "./snippets";
import { renderMemoMarkdown } from "./memoMarkdown";

const { user } = defineProps<{ user: User }>();
const snippetPreference = useSnippetPreference(user.id);
const emit = defineEmits<{ sessionExpired: [] }>();
const route = useRoute();
const router = useRouter();
const selected = computed(() =>
  typeof route.params.id === "string" ? route.params.id : "",
);
const navigation = ref(true),
  tools = ref(false),
  snippetDirty = ref(false);
const markdownEditor = ref<InstanceType<typeof MarkdownEditor>>();
const editing = ref(false);
const finishing = ref(false);
const memoToolbar = ref<HTMLElement>();
const editButton = ref<HTMLButtonElement>();
const modeButton = ref<HTMLButtonElement>();
const reader = ref<HTMLElement>();
let readingAnchor: { scroll: number; line?: number; offset?: number };
useUpdateBlocker(
  "문법 도구 편집",
  computed(() => snippetDirty.value),
);
function closeTools() {
  if (snippetDirty.value && !confirm("저장하지 않은 문법 입력을 닫을까요?"))
    return;
  tools.value = false;
  snippetDirty.value = false;
}
async function insertSnippet(text: string) {
  tools.value = false;
  snippetDirty.value = false;
  await nextTick();
  if (editing.value && !finishing.value) markdownEditor.value?.insert(text);
}
const items = ref<MemoSummary[]>([]);
const query = ref("");
const matches = computed(() =>
  items.value.filter((item) =>
    (item.title || "제목 없음")
      .toLocaleLowerCase()
      .includes(query.value.trim().toLocaleLowerCase()),
  ),
);
const nextCursor = ref<string | null>(null);
const listLoading = ref(false);
const listError = ref("");
const editorLoading = ref(false);
const editorError = ref("");
const editor = ref<Editor | null>(null);
const renderedBody = computed(() =>
  renderMemoMarkdown(editor.value?.saved?.body ?? ""),
);
useUpdateBlocker(
  "메모 편집·저장",
  computed(() => !!editor.value && (editor.value.dirty || editor.value.saving)),
);
const date = new Intl.DateTimeFormat("ko-KR", { dateStyle: "short" });
let timer: ReturnType<typeof setTimeout> | undefined;
let listSequence = 0;
let editorSequence = 0;

type Editor = MemoContent & {
  id: string;
  version: number | null;
  requestKey: string | null;
  saved: MemoContent | null;
  dirty: boolean;
  draftStored: boolean;
  saving: boolean;
  message: string;
  conflict: Memo | null;
};

function errorText(error: unknown, fallback: string) {
  if (error instanceof ApiError && error.status === 401) emit("sessionExpired");
  return error instanceof ApiError ? error.message : fallback;
}

async function loadList(append = false) {
  const sequence = ++listSequence;
  listLoading.value = true;
  listError.value = "";
  try {
    const page = await api.list(append ? nextCursor.value : null);
    if (sequence !== listSequence) return;
    const memos = append ? [...items.value, ...page.items] : page.items;
    items.value = [...new Map(memos.map((item) => [item.id, item])).values()];
    nextCursor.value = page.next_cursor;
  } catch (error) {
    if (sequence === listSequence)
      listError.value = errorText(error, "메모 목록을 불러오지 못했습니다.");
  } finally {
    if (sequence === listSequence) listLoading.value = false;
  }
}

function storedKey(id: string) {
  return draftKey(user.id, id);
}

async function open(id: string) {
  clearTimeout(timer);
  editing.value = id === "new";
  tools.value = false;
  snippetDirty.value = false;
  if (!id) navigation.value = true;
  if (id === "new") query.value = "";
  const sequence = ++editorSequence;
  editor.value = null;
  editorError.value = "";
  editorLoading.value = !!id && id !== "new";
  if (!id) return;

  const draft = readDraft(storedKey(id));
  try {
    const memo = id === "new" ? null : await api.read(id);
    if (sequence !== editorSequence) return;
    const draftDiffers =
      !!draft &&
      (draft.title !== (memo?.title ?? "") ||
        draft.body !== (memo?.body ?? ""));
    editor.value = {
      id,
      saved: memo,
      title: draft?.title ?? memo?.title ?? "",
      body: draft?.body ?? memo?.body ?? "",
      version: draft?.version ?? memo?.version ?? null,
      requestKey:
        id === "new" ? (draft?.requestKey ?? crypto.randomUUID()) : null,
      dirty: draftDiffers || (id === "new" && !!draft),
      draftStored: !!draft,
      saving: false,
      message:
        draftDiffers && (!memo || draft.version === memo.version)
          ? "이 브라우저의 초안을 불러왔습니다."
          : "",
      conflict:
        draftDiffers && memo && draft.version !== memo.version ? memo : null,
    };
    if (draft && memo && !draftDiffers) {
      editor.value.version = memo.version;
      writeDraft(storedKey(id), null);
    }
  } catch (error) {
    if (sequence === editorSequence)
      editorError.value = errorText(error, "메모를 불러오지 못했습니다.");
  } finally {
    if (sequence === editorSequence) editorLoading.value = false;
  }
}

function persist(current: Editor) {
  current.draftStored = writeDraft(storedKey(current.id), {
    title: current.title,
    body: current.body,
    version: current.version,
    requestKey: current.requestKey,
  });
}

function edit(field: keyof MemoContent, event: Event) {
  const current = editor.value;
  if (!current) return;
  current[field] = (
    event.target as HTMLInputElement | HTMLTextAreaElement
  ).value;
  current.dirty = true;
  persist(current);
  current.message = !current.draftStored
    ? "초안을 보관할 수 없습니다. 화면을 떠나기 전에 내용을 복사해 두세요."
    : current.conflict
      ? "저장을 멈췄습니다. 아래에서 두 내용을 비교해 주세요."
      : current.id === "new"
        ? "처음에는 완료를 눌러 메모를 저장하세요."
        : "자동 저장 대기 중";
  schedule(current);
}

function schedule(current: Editor) {
  clearTimeout(timer);
  if (current.id !== "new" && !current.saving && !current.conflict) {
    timer = setTimeout(() => void save(current), 800);
  }
}

async function latest(current: Editor) {
  try {
    current.conflict = await api.read(current.id);
    current.saved = current.conflict;
    current.message = "저장을 멈췄습니다. 아래에서 두 내용을 비교해 주세요.";
  } catch (error) {
    current.message = errorText(
      error,
      "서버 버전을 불러오지 못했습니다. 다시 시도해 주세요.",
    );
  }
}

async function save(current: Editor) {
  clearTimeout(timer);
  if (current.saving || !current.dirty || current.conflict) return;

  current.saving = true;
  current.message = "저장 중";
  const content = { title: current.title, body: current.body };

  try {
    const isNew = current.id === "new";
    const memo = isNew
      ? await api.create(content, current.requestKey!)
      : await api.update(current.id, content, current.version!);
    if (isNew) {
      if (
        (memo.title !== content.title || memo.body !== content.body) &&
        !writeDraft(storedKey(memo.id), {
          ...content,
          version: null,
          requestKey: null,
        })
      ) {
        current.message =
          "앞서 저장된 메모가 있습니다. 새 초안을 보관할 수 없어 현재 화면에 유지합니다.";
        return;
      }
      writeDraft(storedKey("new"), null);
      current.dirty = false;
      current.saving = false;
      await router.replace(`/memos/${memo.id}`);
    } else {
      current.version = memo.version;
      current.saved = memo;
      current.dirty =
        current.title !== content.title || current.body !== content.body;
      if (current.dirty) persist(current);
      else writeDraft(storedKey(current.id), null);
      current.message = current.dirty
        ? "추가 변경사항 저장 대기 중"
        : "저장했습니다.";
    }
    void loadList();
  } catch (error) {
    if (
      error instanceof ApiError &&
      error.status === 409 &&
      current.id !== "new"
    ) {
      await latest(current);
    } else {
      current.message = errorText(
        error,
        "저장에 실패했습니다. 다시 시도해 주세요.",
      );
    }
    return;
  } finally {
    current.saving = false;
  }
  if (current.dirty) schedule(current);
}

function readingBlocks() {
  return Array.from(
    reader.value?.querySelectorAll<HTMLElement>("[data-memo-line]") ?? [],
  );
}

async function startEditing() {
  const current = editor.value;
  if (!current) return;
  const top = (memoToolbar.value?.getBoundingClientRect().bottom ?? 0) + 8;
  const blocks = readingBlocks();
  const block =
    reader.value && reader.value.getBoundingClientRect().top <= top
      ? (blocks
          .filter((element) => {
            const rect = element.getBoundingClientRect();
            return rect.top <= top && rect.bottom > top;
          })
          .at(-1) ??
        blocks.find((element) => element.getBoundingClientRect().top > top))
      : undefined;
  readingAnchor = { scroll: window.scrollY };
  if (block) {
    readingAnchor.line = Number(block.dataset.memoLine);
    readingAnchor.offset = block.getBoundingClientRect().top;
  }
  editing.value = true;
  await nextTick();
  if (editor.value !== current) return;
  modeButton.value?.focus({ preventScroll: true });
  if (readingAnchor.line !== undefined)
    markdownEditor.value?.revealLine(
      readingAnchor.line,
      Math.max(
        top,
        (memoToolbar.value?.getBoundingClientRect().bottom ?? 0) + 8,
      ),
    );
}

async function finishEditing(current: Editor) {
  if (finishing.value || current.saving || current.conflict) return;
  finishing.value = true;
  try {
    if (current.dirty) await save(current);
    if (editor.value !== current || current.dirty || current.id === "new")
      return;

    const line = markdownEditor.value?.readingLine() ?? readingAnchor.line;
    editing.value = false;
    tools.value = false;
    await nextTick();
    if (editor.value !== current) return;
    editButton.value?.focus({ preventScroll: true });
    if (line !== undefined) {
      const blocks = readingBlocks();
      const block =
        blocks
          .filter((element) => {
            const from = Number(element.dataset.memoLine);
            return (
              from === line ||
              (from < line && Number(element.dataset.memoEnd) >= line)
            );
          })
          .at(-1) ??
        blocks.find((element) => Number(element.dataset.memoLine) > line) ??
        blocks.at(-1);
      if (block) {
        const top = block.getBoundingClientRect().top;
        window.scrollTo(0, window.scrollY + top - (readingAnchor.offset ?? 0));
        return;
      }
    }
    if (window.scrollY !== readingAnchor.scroll)
      window.scrollTo(0, readingAnchor.scroll);
  } finally {
    finishing.value = false;
  }
}

function resolveConflict(current: Editor, keepDraft: boolean) {
  const server = current.conflict;
  if (!server) return;
  current.version = server.version;
  current.saved = server;
  current.conflict = null;
  if (keepDraft) {
    current.dirty = true;
    persist(current);
    void save(current);
  } else {
    current.title = server.title;
    current.body = server.body;
    current.dirty = false;
    current.message = "서버 버전을 불러왔습니다.";
    writeDraft(storedKey(current.id), null);
  }
}

async function remove(current: Editor) {
  if (
    current.version === null ||
    !window.confirm("이 메모를 삭제할까요? 작성 중인 초안도 함께 사라집니다.")
  )
    return;
  clearTimeout(timer);
  current.saving = true;
  try {
    await api.delete(current.id, current.version);
    writeDraft(storedKey(current.id), null);
    current.dirty = false;
    current.saving = false;
    await router.replace("/memos");
    void loadList();
  } catch (error) {
    if (error instanceof ApiError && error.status === 409)
      await latest(current);
    else current.message = errorText(error, "삭제에 실패했습니다.");
  } finally {
    current.saving = false;
  }
}

function canLeave() {
  if (
    snippetDirty.value &&
    !confirm("저장하지 않은 문법 입력을 버리고 이동할까요?")
  )
    return false;
  const current = editor.value;
  if (current?.saving) {
    current.message = "저장이 끝날 때까지 기다려 주세요.";
    return false;
  }
  return (
    !current?.dirty ||
    current.draftStored ||
    window.confirm("보관하지 못한 초안을 버리고 이동할까요?")
  );
}

function beforeUnload(event: BeforeUnloadEvent) {
  const current = editor.value;
  if (
    snippetDirty.value ||
    current?.saving ||
    (current?.dirty && !current.draftStored)
  )
    event.preventDefault();
}

onBeforeRouteLeave(canLeave);
onBeforeRouteUpdate(canLeave);
function editBody(value: string) {
  edit("body", { target: { value } } as unknown as Event);
}
watch(selected, open, { immediate: true });

onMounted(() => {
  window.addEventListener("beforeunload", beforeUnload);
  void loadList();
});
onBeforeUnmount(() => {
  clearTimeout(timer);
  ++listSequence;
  ++editorSequence;
  window.removeEventListener("beforeunload", beforeUnload);
});
</script>

<template>
  <main class="memo-focus" aria-label="메모" :class="{ browsing: navigation }">
    <div
      ref="memoToolbar"
      class="memo-toolbar"
      :class="{ 'memo-toolbar-active': editor }"
    >
      <div class="memo-chrome">
        <input
          v-if="navigation"
          v-model="query"
          class="memo-search"
          type="search"
          aria-label="불러온 메모 제목 검색"
          :placeholder="nextCursor ? '불러온 제목 검색' : '제목 검색'"
        />
        <IconButton
          :label="navigation ? '집중 모드' : '목록 보기'"
          :name="navigation ? 'focus' : 'list'"
          :disabled="!editor && navigation"
          :aria-expanded="navigation"
          @click="navigation = !navigation"
        />
        <button
          v-if="editor && !editing"
          ref="editButton"
          type="button"
          class="quiet icon-button"
          :aria-label="editor.dirty ? '초안 이어쓰기' : '편집'"
          :title="editor.dirty ? '초안 이어쓰기' : '편집'"
          @click="startEditing"
        >
          <Pencil :size="20" aria-hidden="true" />
        </button>
        <IconButton
          v-if="editor && editing && editor.id !== 'new'"
          class="danger"
          name="delete"
          label="메모 삭제"
          :disabled="editor.saving || !!editor.conflict"
          @click="remove(editor)"
        />
        <IconButton
          v-if="editor && editing"
          label="문법 도구"
          name="code"
          :aria-expanded="tools"
          @click="tools = true"
        />
        <button
          v-if="editor && editing"
          ref="modeButton"
          type="submit"
          form="memo-form"
          class="quiet icon-button"
          aria-label="완료"
          title="완료"
          :disabled="
            finishing ||
            editor.saving ||
            !!editor.conflict ||
            (editor.id === 'new' && !editor.dirty)
          "
        >
          <Check :size="20" aria-hidden="true" />
        </button>
        <RouterLink
          to="/memos/new"
          class="button icon-button"
          aria-label="새 메모"
          title="새 메모"
          ><Plus :size="20" aria-hidden="true"
        /></RouterLink>
      </div>
      <p v-if="editor && editing" class="memo-save-status muted" role="status">
        {{ editor.message }}
      </p>
    </div>
    <aside v-if="navigation" class="memo-list" aria-label="메모 목록">
      <p v-if="listError" role="alert">
        {{ listError }}
        <button type="button" class="quiet" @click="loadList()">
          다시 시도
        </button>
      </p>
      <p v-else-if="listLoading && !items.length" role="status">
        메모를 불러오고 있습니다.
      </p>
      <p v-else-if="!items.length" class="muted">
        오른쪽 위의 새 메모 아이콘으로 첫 메모를 작성하세요.
      </p>
      <p v-else-if="!matches.length" class="muted">
        불러온 메모에 검색 결과가 없습니다.
      </p>
      <ul v-if="matches.length">
        <li v-for="item in matches" :key="item.id">
          <RouterLink :to="`/memos/${item.id}`">
            <span>{{ item.title || "제목 없음" }}</span>
            <time :datetime="item.updated_at">{{
              date.format(new Date(item.updated_at))
            }}</time>
          </RouterLink>
        </li>
      </ul>
      <button
        v-if="nextCursor"
        type="button"
        class="quiet"
        :disabled="listLoading"
        @click="loadList(true)"
      >
        더 보기
      </button>
    </aside>
    <OverlayPanel v-if="tools" title="문법 도구" @close="closeTools"
      ><SnippetTools
        :preferences="snippetPreference"
        @insert="insertSnippet"
        @editing="snippetDirty = $event"
    /></OverlayPanel>
    <section
      class="memo-editor"
      :aria-label="editing ? '메모 편집' : '메모 읽기'"
    >
      <p v-if="editorLoading" role="status">메모를 불러오고 있습니다.</p>
      <p v-else-if="editorError" role="alert">
        {{ editorError }}
        <button type="button" class="quiet" @click="open(selected)">
          다시 시도
        </button>
      </p>
      <form
        v-else-if="editor && editing"
        id="memo-form"
        @submit.prevent="finishEditing(editor)"
      >
        <label class="visually-hidden" for="memo-title">제목</label>
        <input
          id="memo-title"
          placeholder="제목 없음"
          :value="editor.title"
          maxlength="200"
          :disabled="
            finishing ||
            (editor.saving && (editor.id === 'new' || !!editor.conflict))
          "
          @input="edit('title', $event)"
        />
        <MarkdownEditor
          :key="editor.id"
          ref="markdownEditor"
          :model-value="editor.body"
          :disabled="
            finishing ||
            (editor.saving && (editor.id === 'new' || !!editor.conflict))
          "
          @update:model-value="editBody"
        />
        <div v-if="editor.conflict" class="conflict">
          <p>위의 초안과 아래의 서버 내용 중 하나만 남습니다.</p>
          <h2>서버에 저장된 내용</h2>
          <strong>{{ editor.conflict.title || "제목 없음" }}</strong>
          <pre>{{ editor.conflict.body }}</pre>
          <div class="toolbar">
            <button
              type="button"
              class="quiet"
              @click="resolveConflict(editor, false)"
            >
              초안 버리고 서버 내용 사용
            </button>
            <button type="button" @click="resolveConflict(editor, true)">
              내 초안으로 덮어쓰기
            </button>
          </div>
        </div>
      </form>
      <article v-else-if="editor?.saved" class="memo-reader">
        <p v-if="editor.dirty" class="muted" role="status">
          이 브라우저에 초안이 있습니다.
        </p>
        <h1>{{ editor.saved.title || "제목 없음" }}</h1>
        <!-- eslint-disable-next-line vue/no-v-html -- Markdown renderer escapes raw HTML and rejects unsafe link protocols. -->
        <div
          v-if="renderedBody"
          ref="reader"
          class="memo-prose"
          v-html="renderedBody"
        />
        <p v-else class="muted">본문이 없습니다.</p>
      </article>
      <p v-else class="muted">
        목록에서 메모를 선택하거나 새 메모를 작성하세요.
      </p>
    </section>
  </main>
</template>
