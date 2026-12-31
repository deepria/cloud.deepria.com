<script setup lang="ts">
import { ChevronRight, Flag } from "@lucide/vue";
import IconButton from "./IconButton.vue";
import TaskCategoryTabs from "./TaskCategoryTabs.vue";
import { mergeTabGroups, parseTabGroups, type TabGroup } from "./taskTabGroups";
import PreferenceSyncStatus from "./PreferenceSyncStatus.vue";
import { useDelayedLoading } from "./useDelayedLoading";
import {
  mergeCollapsedGroups,
  readLegacy,
  useAccountPreference,
} from "./accountPreference";
import {
  computed,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  shallowReactive,
} from "vue";
import { useUpdateBlocker } from "./pwa";
import { onBeforeRouteLeave } from "vue-router";
import {
  api,
  ApiError,
  type TaskAction,
  type TaskItem,
  type TaskWorkspace,
  type User,
} from "./api";
import {
  filterTasks,
  safeTaskUrl,
  movedIds,
  TaskCommands,
  type CompletionFilter,
  type TaskSort,
} from "./taskWorkspace";
const { user } = defineProps<{ user: User }>();
const collapsedKey = `cloud.tasks.collapsed-groups.${user.id}`;
const collapsePreference = useAccountPreference<string[]>({
  key: "task-collapsed-groups",
  legacyKey: collapsedKey,
  legacy: readLegacy(collapsedKey, (raw) => {
    const stored: unknown = JSON.parse(raw);
    return Array.isArray(stored)
      ? [
          ...new Set(
            stored.filter((id): id is string => typeof id === "string"),
          ),
        ]
      : null;
  }),
  initial: [],
  merge: mergeCollapsedGroups,
  loadOnMount: false,
});
const tabGroupsKey = `cloud.tasks.category-tab-groups.${user.id}`;
const tabPreference = useAccountPreference<TabGroup[]>({
  key: "task-tab-groups",
  legacyKey: tabGroupsKey,
  legacy: readLegacy(tabGroupsKey, parseTabGroups),
  initial: [],
  merge: mergeTabGroups,
  loadOnMount: false,
});
const {
  value: collapsedGroups,
  ready: collapseReady,
  busy: collapseBusy,
  conflict: collapseConflict,
  error: collapseError,
  refresh: refreshCollapse,
  resolve: resolveCollapse,
} = collapsePreference;
const emit = defineEmits<{ "session-expired": [] }>();
const board = ref<TaskWorkspace>({ version: 1, tasks: [], groups: [] });
const loaded = ref(false),
  busy = ref(false),
  error = ref(""),
  notice = ref("");
const firstLoad = ref(true);
const showSkeleton = useDelayedLoading(firstLoad);
const quickTitle = ref("");
const selectedGroup = ref("all"),
  filter = ref<CompletionFilter>("open"),
  sort = ref<TaskSort>("manual");
const editorId = ref<string | null>(null),
  editorVersion = ref(1),
  conflict = ref(false);
const form = reactive({
  title: "",
  notes: "",
  group_id: "",
  priority: 0,
  completed: false,
  due_date: "",
  action_url: "",
  action_label: "",
});
const groupId = ref<string | null>(null),
  groupName = ref(""),
  groupVersion = ref(1),
  groupConflict = ref(false);
const commands = shallowReactive(new TaskCommands(api.taskAction));
let alive = true;
const taskDirty = computed(
  () =>
    editorId.value !== null ||
    !!form.title ||
    !!form.notes ||
    !!form.due_date ||
    !!form.action_url ||
    !!form.action_label ||
    form.priority !== 0 ||
    form.completed,
);
const groupDirty = computed(() => groupId.value !== null || !!groupName.value);
const hasPending = computed(() => !!commands.pending);
const unresolved = computed(() => hasPending.value && !busy.value);
useUpdateBlocker(
  "할 일·그룹 편집",
  computed(
    () =>
      busy.value ||
      taskDirty.value ||
      groupDirty.value ||
      !!quickTitle.value ||
      hasPending.value,
  ),
);
const mutationBlocked = computed(
  () => busy.value || !loaded.value || unresolved.value,
);
const otherBlocked = computed(
  () => mutationBlocked.value || taskDirty.value || groupDirty.value,
);
const visible = computed(() =>
  filterTasks(board.value.tasks, selectedGroup.value, filter.value, sort.value),
);
const groupTasks = computed(() =>
  board.value.tasks.filter(
    (task) =>
      selectedGroup.value === "all" ||
      (task.group_id ?? "none") === selectedGroup.value,
  ),
);
const doneCount = computed(
  () => groupTasks.value.filter((task) => task.completed).length,
);
const expanded = ref<string | null>(null);
const managing = ref(false);
const groupLabels = computed(
  () =>
    new Map(
      board.value.groups.map((group, index) => [
        group.id,
        {
          name: group.name,
          color: ["#a89ff8", "#73d1c1", "#ffb374", "#ee99ba"][index % 4],
        },
      ]),
    ),
);
const categories = computed(() =>
  board.value.groups.map(({ id, name }) => ({
    id,
    name,
    color: groupLabels.value.get(id)?.color,
  })),
);
const sections = computed(() => {
  if (selectedGroup.value !== "all") {
    return [
      {
        id: selectedGroup.value,
        label: undefined,
        tasks: visible.value,
        editing: false,
        collapsed: false,
      },
    ];
  }
  const tasksByGroup = new Map<string, TaskItem[]>();
  for (const task of visible.value) {
    const id = task.group_id ?? "none";
    const tasks = tasksByGroup.get(id) ?? [];
    tasks.push(task);
    tasksByGroup.set(id, tasks);
  }
  return [...board.value.groups.map((group) => group.id), "none"].flatMap(
    (id) => {
      const tasks = tasksByGroup.get(id);
      if (!tasks?.length) return [];
      const editing = tasks.some((task) => task.id === editorId.value);
      return [
        {
          id,
          label: groupLabels.value.get(id) ?? {
            name: "미분류",
            color: undefined,
          },
          tasks,
          editing,
          collapsed: !editing && collapsedGroups.value.includes(id),
        },
      ];
    },
  );
});
function toggleGroup(id: string) {
  expanded.value = null;
  const current = collapsedGroups.value;
  void collapsePreference.save(
    current.includes(id)
      ? current.filter((group) => group !== id)
      : [...current, id],
  );
}
const priorities = ["없음", "낮음", "보통", "높음"];
function report(e: unknown) {
  if (!alive) return;
  error.value = e instanceof Error ? e.message : "할 일 요청에 실패했습니다.";
  if (e instanceof ApiError && (e.status === 401 || e.status === 403))
    emit("session-expired");
}
function setBoard(value: TaskWorkspace) {
  board.value = value;
  loaded.value = true;
  if (
    !taskDirty.value &&
    form.group_id &&
    !value.groups.some((g) => g.id === form.group_id)
  )
    form.group_id = "";
  if (
    !["all", "none"].includes(selectedGroup.value) &&
    !value.groups.some((g) => g.id === selectedGroup.value)
  )
    selectedGroup.value = "none";
}
async function reload() {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    const tasks = api.tasks();
    if (!loaded.value) {
      // Bound the wait for optional settings, including automatic legacy import.
      const signal = AbortSignal.timeout(1200);
      await Promise.allSettled([
        tasks,
        refreshCollapse(signal),
        tabPreference.refresh(signal),
      ]);
    }
    const value = await tasks;
    if (alive) setBoard(value);
  } catch (e) {
    report(e);
  } finally {
    firstLoad.value = false;
    busy.value = false;
  }
}
function resetTask() {
  editorId.value = null;
  conflict.value = false;
  Object.assign(form, {
    title: "",
    notes: "",
    group_id: ["all", "none"].includes(selectedGroup.value)
      ? ""
      : selectedGroup.value,
    priority: 0,
    completed: false,
    due_date: "",
    action_url: "",
    action_label: "",
  });
}
function resetGroup() {
  groupId.value = null;
  groupName.value = "";
  groupConflict.value = false;
}
function finish(action: TaskAction) {
  if (action.type === "create_task") quickTitle.value = "";
  if (action.type === "create_task" || action.type === "edit_task") resetTask();
  if (action.type === "create_group" || action.type === "rename_group")
    resetGroup();
  if (
    action.type === "delete_group" &&
    collapsedGroups.value.includes(action.id)
  )
    void collapsePreference.save(
      collapsedGroups.value.filter((id) => id !== action.id),
    );
  const messages: Record<TaskAction["type"], string> = {
    create_task:
      filter.value === "done"
        ? "할 일을 추가했습니다. 상태를 ‘미완료’로 바꾸면 볼 수 있습니다."
        : "할 일을 추가했습니다.",
    edit_task: "할 일을 수정했습니다.",
    complete_task:
      action.type === "complete_task" && action.completed
        ? "완료로 표시했습니다. 완료 보기에서 확인할 수 있습니다."
        : "미완료로 되돌렸습니다.",
    delete_task: "할 일을 삭제했습니다.",
    create_group: "그룹을 추가했습니다.",
    rename_group: "그룹 이름을 수정했습니다.",
    delete_group: "그룹을 삭제하고 할 일을 미분류로 옮겼습니다.",
    order_tasks: "할 일 표시 순서를 저장했습니다.",
    order_groups: "그룹 표시 순서를 저장했습니다.",
  };
  notice.value = messages[action.type];
}
async function failure(e: unknown) {
  report(e);
  if (e instanceof ApiError && (e.status === 409 || e.status === 404)) {
    if (editorId.value) conflict.value = true;
    if (groupId.value) groupConflict.value = true;
    try {
      const value = await api.tasks();
      if (alive) setBoard(value);
    } catch {
      /* Keep the original error and draft. */
    }
  }
}
async function act(action: TaskAction, version = board.value.version) {
  if (mutationBlocked.value) return;
  busy.value = true;
  error.value = "";
  notice.value = "";
  try {
    const value = await commands.start(action, version);
    if (alive) {
      setBoard(value);
      finish(action);
    }
  } catch (e) {
    await failure(e);
  } finally {
    busy.value = false;
  }
}
async function retry() {
  const pending = commands.pending;
  if (!pending || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    const value = await commands.retry();
    if (alive) {
      setBoard(value);
      finish(pending.action);
    }
  } catch (e) {
    await failure(e);
  } finally {
    busy.value = false;
  }
}
async function quickAdd() {
  if (otherBlocked.value || !quickTitle.value.trim()) return;
  await act({
    type: "create_task",
    title: quickTitle.value.trim(),
    notes: "",
    priority: 0,
    group_id: ["all", "none"].includes(selectedGroup.value)
      ? null
      : selectedGroup.value,
  });
}
async function saveTask() {
  const content = {
    title: form.title,
    notes: form.notes,
    group_id: form.group_id || null,
    priority: Number(form.priority),
    due_date: form.due_date || null,
    action_url: form.action_url.trim() || null,
    action_label: form.action_label.trim() || null,
  };
  if (editorId.value)
    await act(
      {
        type: "edit_task",
        id: editorId.value,
        ...content,
        completed: form.completed,
      },
      editorVersion.value,
    );
  else await act({ type: "create_task", ...content });
}
function editTask(task: TaskItem) {
  if (otherBlocked.value) return;
  expanded.value = null;
  editorId.value = task.id;
  editorVersion.value = board.value.version;
  conflict.value = false;
  Object.assign(form, {
    title: task.title,
    notes: task.notes,
    group_id: task.group_id ?? "",
    priority: task.priority,
    completed: task.completed,
    due_date: task.due_date ?? "",
    action_url: task.action_url ?? "",
    action_label: task.action_label ?? "",
  });
  // The editor opens inline without moving focus away from the selected item.
}
function latestTask() {
  const task = board.value.tasks.find((t) => t.id === editorId.value);
  if (
    !confirm(
      "입력 중인 내용을 최신 서버 내용으로 바꿀까요? 현재 입력은 사라집니다.",
    )
  )
    return;
  if (!task) {
    resetTask();
    return;
  }
  editorVersion.value = board.value.version;
  conflict.value = false;
  Object.assign(form, {
    title: task.title,
    notes: task.notes,
    group_id: task.group_id ?? "",
    priority: task.priority,
    completed: task.completed,
    due_date: task.due_date ?? "",
    action_url: task.action_url ?? "",
    action_label: task.action_label ?? "",
  });
}
function selectGroup(id: string) {
  expanded.value = null;
  selectedGroup.value = id;
  if (!taskDirty.value) form.group_id = ["all", "none"].includes(id) ? "" : id;
}
function editGroup(id: string) {
  if (otherBlocked.value) return;
  groupId.value = id;
  groupName.value = board.value.groups.find((g) => g.id === id)?.name ?? "";
  groupVersion.value = board.value.version;
  groupConflict.value = false;
}
function latestGroup() {
  if (!confirm("입력 중인 그룹 이름을 최신 내용으로 바꿀까요?")) return;
  const group = board.value.groups.find((g) => g.id === groupId.value);
  if (!group) {
    resetGroup();
    return;
  }
  groupName.value = group.name;
  groupVersion.value = board.value.version;
  groupConflict.value = false;
}
async function saveGroup() {
  if (groupId.value)
    await act(
      { type: "rename_group", id: groupId.value, name: groupName.value },
      groupVersion.value,
    );
  else await act({ type: "create_group", name: groupName.value });
}
async function complete(task: TaskItem, event: Event) {
  await act({ type: "complete_task", id: task.id, completed: !task.completed });
  if (alive)
    (event.target as HTMLInputElement).checked =
      board.value.tasks.find((t) => t.id === task.id)?.completed ??
      task.completed;
}
async function deleteTask(task: TaskItem) {
  if (
    otherBlocked.value ||
    !confirm(`“${task.title}” 할 일을 삭제할까요? 되돌릴 수 없습니다.`)
  )
    return;
  await act({ type: "delete_task", id: task.id });
}
async function deleteGroup(id: string, name: string) {
  if (
    otherBlocked.value ||
    !confirm(
      `“${name}” 그룹을 삭제할까요? 할 일은 삭제하지 않고 미분류로 옮깁니다.`,
    )
  )
    return;
  await act({ type: "delete_group", id });
}
async function moveTaskToGroup(task: TaskItem, event: Event) {
  const select = event.target as HTMLSelectElement;
  const group = select.value;
  select.value = "";
  if (otherBlocked.value || !group) return;
  const group_id = group === "none" ? null : group;
  if (group_id === task.group_id) return;
  expanded.value = null;
  await act({
    type: "edit_task",
    id: task.id,
    title: task.title,
    notes: task.notes,
    priority: task.priority,
    completed: task.completed,
    group_id,
  });
}
async function moveTask(id: string, direction: -1 | 1, tasks: TaskItem[]) {
  if (otherBlocked.value || sort.value !== "manual") return;
  const ids = movedIds(board.value.tasks, tasks, id, direction);
  if (ids) await act({ type: "order_tasks", ids });
}
async function moveGroup(id: string, direction: -1 | 1) {
  if (otherBlocked.value) return;
  const ids = movedIds(board.value.groups, board.value.groups, id, direction);
  if (ids) await act({ type: "order_groups", ids });
}
function beforeUnload(event: BeforeUnloadEvent) {
  if (
    taskDirty.value ||
    groupDirty.value ||
    quickTitle.value ||
    hasPending.value
  )
    event.preventDefault();
}
onBeforeRouteLeave(
  () =>
    !(
      taskDirty.value ||
      groupDirty.value ||
      quickTitle.value ||
      hasPending.value
    ) ||
    confirm(
      "저장하지 않은 입력이나 확인하지 못한 요청이 있습니다. 이 화면을 떠날까요?",
    ),
);
onMounted(async () => {
  window.addEventListener("beforeunload", beforeUnload);
  await reload();
});
onBeforeUnmount(() => {
  alive = false;
  window.removeEventListener("beforeunload", beforeUnload);
});
</script>

<template>
  <main class="task-path-workspace" aria-label="할 일">
    <header class="task-status">
      <span v-if="loaded"
        >남은 할 일 {{ groupTasks.length - doneCount }}개</span
      >
      <progress
        v-if="loaded"
        aria-label="그룹 완료율"
        :max="groupTasks.length || 1"
        :value="doneCount"
      ></progress>
      <span v-if="loaded">{{ doneCount }} / {{ groupTasks.length }} 완료</span>
      <IconButton
        name="refresh"
        label="새로고침"
        :disabled="busy || unresolved"
        @click="reload"
      />
    </header>
    <p v-if="error" class="admin-error" role="alert">{{ error }}</p>
    <p v-if="notice" class="save-notice" role="status">{{ notice }}</p>
    <div v-if="unresolved" class="task-conflict" role="alert">
      <p>
        변경 사항이 반영됐는지 확인하지 못했습니다. 기존 요청을 다시 보내 결과를
        확인하세요.
      </p>
      <button :disabled="busy" @click="retry">요청 결과 다시 확인</button>
    </div>
    <p v-if="!loaded && busy" class="visually-hidden" role="status">
      할 일을 불러오는 중입니다.
    </p>
    <div
      v-if="showSkeleton"
      class="workspace-skeleton task-skeleton"
      aria-hidden="true"
    >
      <div></div>
      <div></div>
      <div v-for="row in 3" :key="row"></div>
    </div>
    <template v-if="loaded">
      <form class="task-quick-add" @submit.prevent="quickAdd">
        <input
          v-model="quickTitle"
          aria-label="새 할 일"
          placeholder="새 할 일 추가"
          required
          maxlength="200"
          :disabled="otherBlocked"
        /><IconButton
          primary
          type="submit"
          name="add"
          label="할 일 추가"
          :disabled="otherBlocked || !quickTitle.trim()"
        />
      </form>
      <div class="filter-bar">
        <TaskCategoryTabs
          :preferences="tabPreference"
          :categories="categories"
          :selected="selectedGroup"
          @select="selectGroup"
        />
        <div class="task-list-filters">
          <select aria-label="상태" v-model="filter">
            <option value="open">미완료</option>
            <option value="done">완료</option>
            <option value="all">전체</option>
          </select>
          <select aria-label="정렬" v-model="sort">
            <option value="manual">수동 순서</option>
            <option value="priority">우선순위순</option>
          </select>
          <IconButton
            name="settings"
            label="그룹 관리"
            :aria-expanded="managing"
            @click="managing = !managing"
          />
        </div>
      </div>
      <section
        v-show="managing"
        class="task-group-management"
        aria-label="그룹 관리"
      >
        <aside class="task-sidebar">
          <ul class="task-groups">
            <li v-for="(group, index) in board.groups" :key="group.id">
              <span>{{ group.name }}</span>
              <div class="group-tools">
                <IconButton
                  name="up"
                  :label="group.name + ' 그룹 위로'"
                  :disabled="otherBlocked || index === 0"
                  @click="moveGroup(group.id, -1)"
                />
                <IconButton
                  name="down"
                  :label="group.name + ' 그룹 아래로'"
                  :disabled="otherBlocked || index === board.groups.length - 1"
                  @click="moveGroup(group.id, 1)"
                />
                <IconButton
                  name="edit"
                  :label="group.name + ' 이름 수정'"
                  :disabled="otherBlocked"
                  @click="editGroup(group.id)"
                />
                <IconButton
                  name="delete"
                  class="danger"
                  :label="group.name + ' 그룹 삭제'"
                  :disabled="otherBlocked"
                  @click="deleteGroup(group.id, group.name)"
                />
              </div>
            </li>
          </ul>
          <form class="group-form" @submit.prevent="saveGroup">
            <label for="group-name">{{
              groupId ? "그룹 이름 수정" : "새 그룹"
            }}</label
            ><input
              id="group-name"
              v-model="groupName"
              required
              maxlength="100"
              :disabled="mutationBlocked || taskDirty"
            />
            <div class="task-form-actions">
              <IconButton
                primary
                type="submit"
                :name="groupId ? 'save' : 'add'"
                :label="groupId ? '이름 저장' : '그룹 추가'"
                :disabled="
                  mutationBlocked ||
                  taskDirty ||
                  groupConflict ||
                  !groupName.trim()
                "
              />
              <IconButton
                v-if="groupDirty"
                name="close"
                label="취소"
                :disabled="mutationBlocked"
                @click="resetGroup"
              />
            </div>
            <button
              v-if="groupConflict"
              type="button"
              class="quiet"
              @click="latestGroup"
            >
              최신 그룹 이름 불러오기
            </button>
          </form>
        </aside>
      </section>
      <p v-if="groupDirty && !managing" class="muted task-hint">
        그룹 관리에서 입력한 내용을 저장하거나 취소하세요.
      </p>
      <p v-else-if="taskDirty || groupDirty" class="muted task-hint">
        입력을 저장하거나 취소한 뒤 다른 항목을 변경할 수 있습니다.
      </p>
      <PreferenceSyncStatus
        label="할 일 목록 접기"
        :busy="collapseBusy"
        :conflict="collapseConflict"
        :error="collapseError"
        @retry="refreshCollapse"
        @resolve="resolveCollapse"
      />
      <div v-if="!visible.length" class="files-empty">
        <template v-if="!board.tasks.length && filter !== 'done'">
          <h2>아직 할 일이 없습니다</h2>
          <p>위 입력란에 첫 할 일을 적고 ＋를 누르세요.</p>
        </template>
        <template v-else>
          <h2>
            {{
              filter === "done"
                ? "완료한 할 일이 없습니다"
                : filter === "open"
                  ? "남은 할 일이 없습니다"
                  : "이 그룹에 할 일이 없습니다"
            }}
          </h2>
          <p v-if="filter !== 'all'">
            완료 여부와 관계없이 보려면 상태를 ‘전체’로 바꾸세요.
          </p>
          <p v-else>위에서 할 일을 추가하거나 다른 그룹을 선택하세요.</p>
        </template>
      </div>
      <template v-else>
        <section
          v-for="section in sections"
          :key="section.id"
          :class="{ 'task-group-section': section.label }"
        >
          <h2 v-if="section.label" class="task-group-heading">
            <button
              type="button"
              class="quiet task-group-toggle"
              :aria-expanded="!section.collapsed"
              :aria-controls="'task-group-' + section.id"
              :disabled="section.editing || !collapseReady"
              @click="toggleGroup(section.id)"
            >
              <ChevronRight :size="16" aria-hidden="true" />
              <i
                class="group-dot"
                :style="{ background: section.label.color }"
                aria-hidden="true"
              ></i>
              <span>{{ section.label.name }}</span>
              <span class="task-group-count">{{ section.tasks.length }}개</span>
            </button>
          </h2>
          <ul
            v-show="!section.collapsed"
            :id="section.label ? 'task-group-' + section.id : undefined"
            class="task-items"
          >
            <li
              v-for="(task, index) in section.tasks"
              :key="task.id"
              :class="{ completed: task.completed }"
            >
              <input
                type="checkbox"
                :checked="task.completed"
                :aria-label="`${task.title} ${task.completed ? '미완료로 변경' : '완료로 변경'}`"
                :disabled="otherBlocked"
                @change="complete(task, $event)"
              />
              <div class="task-item-body">
                <h3>
                  <button
                    class="task-title-button"
                    :aria-expanded="editorId === task.id"
                    :disabled="otherBlocked"
                    @click="editTask(task)"
                  >
                    {{ task.title }}
                  </button>
                </h3>
                <p v-if="task.notes" class="task-notes">{{ task.notes }}</p>
                <div
                  v-if="task.due_date || safeTaskUrl(task.action_url) || safeTaskUrl(task.source_url)"
                  class="task-item-links"
                >
                  <span v-if="task.due_date">마감 <time :datetime="task.due_date">{{ task.due_date }}</time></span>
                  <a
                    v-if="safeTaskUrl(task.action_url)"
                    :href="safeTaskUrl(task.action_url)"
                    target="_blank"
                    rel="noopener noreferrer"
                  >{{ task.action_label || "실행 링크 열기" }}</a>
                  <a
                    v-if="safeTaskUrl(task.source_url)"
                    :href="safeTaskUrl(task.source_url)"
                    target="_blank"
                    rel="noopener noreferrer"
                  >공식 출처</a>
                </div>
                <form
                  v-if="editorId === task.id"
                  id="task-editor"
                  class="task-editor"
                  @submit.prevent="saveTask"
                >
                  <h2>{{ editorId ? "할 일 수정" : "새 할 일" }}</h2>
                  <label for="task-title">제목</label
                  ><input
                    id="task-title"
                    v-model="form.title"
                    required
                    maxlength="200"
                    :disabled="mutationBlocked || groupDirty"
                    placeholder="무엇을 해야 하나요?"
                  />
                  <label for="task-notes"
                    >상세 내용 <span class="muted">선택</span></label
                  ><textarea
                    id="task-notes"
                    v-model="form.notes"
                    rows="3"
                    maxlength="2000"
                    :disabled="mutationBlocked || groupDirty"
                  />
                  <label for="task-due-date">마감일</label>
                  <input
                    id="task-due-date"
                    v-model="form.due_date"
                    type="date"
                    min="0001-01-01"
                    max="9999-12-31"
                    :disabled="mutationBlocked || groupDirty"
                  />
                  <label for="task-action-url">실행 링크</label>
                  <input
                    id="task-action-url"
                    v-model="form.action_url"
                    type="url"
                    placeholder="https://"
                    maxlength="2048"
                    :required="!!form.action_label.trim()"
                    :disabled="mutationBlocked || groupDirty"
                  />
                  <label for="task-action-label">실행 링크 이름</label>
                  <input
                    id="task-action-label"
                    v-model="form.action_label"
                    maxlength="100"
                    :disabled="mutationBlocked || groupDirty"
                  />
                  <div class="task-form-options">
                    <label
                      >그룹<select
                        v-model="form.group_id"
                        :disabled="mutationBlocked || groupDirty"
                      >
                        <option value="">미분류</option>
                        <option
                          v-for="group in board.groups"
                          :key="group.id"
                          :value="group.id"
                        >
                          {{ group.name }}
                        </option>
                      </select></label
                    ><label
                      >우선순위<select
                        v-model.number="form.priority"
                        :disabled="mutationBlocked || groupDirty"
                      >
                        <option
                          v-for="(label, priority) in priorities"
                          :key="priority"
                          :value="priority"
                        >
                          {{ label }}
                        </option>
                      </select></label
                    >
                  </div>
                  <label v-if="editorId" class="task-completed-input"
                    ><input
                      v-model="form.completed"
                      type="checkbox"
                      :disabled="mutationBlocked || groupDirty"
                    />완료한 할 일</label
                  >
                  <div class="task-form-actions">
                    <IconButton
                      primary
                      type="submit"
                      name="save"
                      :label="
                        busy
                          ? '저장 중…'
                          : editorId
                            ? '변경 저장'
                            : '할 일 추가'
                      "
                      :disabled="
                        mutationBlocked ||
                        groupDirty ||
                        conflict ||
                        !form.title.trim()
                      "
                    />
                    <IconButton
                      v-if="taskDirty"
                      name="close"
                      :label="editorId ? '수정 취소' : '입력 지우기'"
                      :disabled="mutationBlocked"
                      @click="resetTask"
                    />
                  </div>
                  <div v-if="conflict" class="task-conflict">
                    <p>
                      최신 내용을 불러오면 지금 입력한 내용이 사라집니다. 필요한
                      부분을 먼저 복사해 두세요.
                    </p>
                    <button
                      type="button"
                      class="quiet"
                      :disabled="busy"
                      @click="latestTask"
                    >
                      최신 내용 불러오기
                    </button>
                  </div>
                </form>
              </div>
              <template v-if="editorId !== task.id">
                <div class="task-meta">
                  <span
                    v-if="task.priority"
                    class="priority"
                    :class="'priority-' + task.priority"
                    :title="'우선순위 ' + priorities[task.priority]"
                    ><Flag :size="14" aria-hidden="true" /><span
                      class="visually-hidden"
                      >우선순위 {{ priorities[task.priority] }}</span
                    ></span
                  >
                  <span class="task-tag"
                    ><i
                      class="group-dot"
                      :style="{
                        background: groupLabels.get(task.group_id ?? '')?.color,
                      }"
                    ></i
                    >{{
                      groupLabels.get(task.group_id ?? "")?.name ?? "미분류"
                    }}</span
                  >
                  <IconButton
                    name="more"
                    :label="task.title + ' 더보기'"
                    :aria-expanded="expanded === task.id"
                    :disabled="otherBlocked"
                    @click="expanded = expanded === task.id ? null : task.id"
                  />
                </div>
                <div
                  v-if="expanded === task.id"
                  class="task-item-actions"
                  @keydown.esc="expanded = null"
                >
                  <IconButton
                    name="edit"
                    label="수정"
                    :disabled="otherBlocked"
                    @click="editTask(task)"
                  />
                  <select
                    v-if="board.groups.length"
                    class="task-group-move"
                    :aria-label="task.title + ' 그룹으로 이동'"
                    :disabled="otherBlocked"
                    @change="moveTaskToGroup(task, $event)"
                  >
                    <option value="" selected disabled>그룹으로 이동</option>
                    <option v-if="task.group_id !== null" value="none">
                      미분류
                    </option>
                    <template v-for="group in board.groups" :key="group.id">
                      <option
                        v-if="task.group_id !== group.id"
                        :value="group.id"
                      >
                        {{ group.name }}
                      </option>
                    </template>
                  </select>
                  <template v-if="sort === 'manual'">
                    <IconButton
                      name="up"
                      :label="task.title + ' 위로'"
                      :disabled="otherBlocked || index === 0"
                      @click="moveTask(task.id, -1, section.tasks)"
                    />
                    <IconButton
                      name="down"
                      :label="task.title + ' 아래로'"
                      :disabled="
                        otherBlocked || index === section.tasks.length - 1
                      "
                      @click="moveTask(task.id, 1, section.tasks)"
                    />
                  </template>
                  <IconButton
                    name="delete"
                    class="danger"
                    :label="task.title + ' 삭제'"
                    :disabled="otherBlocked"
                    @click="deleteTask(task)"
                  />
                </div>
              </template>
            </li>
          </ul>
        </section>
      </template>
    </template>
  </main>
</template>
