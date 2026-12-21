<script setup lang="ts">
import { ChevronRight } from "@lucide/vue";
import { computed, ref } from "vue";
import IconButton from "./IconButton.vue";
import OverlayPanel from "./OverlayPanel.vue";

type Category = { id: string; name: string; color?: string };
type TabGroup = {
  id: string;
  name: string;
  tabs: string[];
  collapsed: boolean;
};

const props = defineProps<{
  userId: string;
  categories: Category[];
  selected: string;
}>();
const emit = defineEmits<{ select: [id: string] }>();
const storageKey = `cloud.tasks.category-tab-groups.${props.userId}`;
const groups = ref(readGroups());
const draft = ref<TabGroup | null>(null);
const storageError = ref(false);

function readGroups(): TabGroup[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    if (Array.isArray(saved)) {
      return saved.filter(
        (group): group is TabGroup =>
          group &&
          typeof group.id === "string" &&
          typeof group.name === "string" &&
          typeof group.collapsed === "boolean" &&
          Array.isArray(group.tabs) &&
          group.tabs.every((tab: unknown) => typeof tab === "string"),
      );
    }
  } catch {
    // Tabs remain usable when storage is unavailable.
  }
  return [];
}

const tabOwners = computed(() => {
  const owners = new Map<string, TabGroup>();
  for (const group of groups.value) {
    for (const id of group.tabs) owners.set(id, group);
  }
  return owners;
});

const entries = computed(() => {
  const rows: { id: string; group: TabGroup | undefined; tabs: Category[] }[] =
    [];
  const groupedRows = new Map<string, (typeof rows)[number]>();
  for (const tab of props.categories) {
    const group = tabOwners.value.get(tab.id);
    const row = group && groupedRows.get(group.id);
    if (row) {
      row.tabs.push(tab);
      continue;
    }
    const entry = { id: group?.id ?? tab.id, group, tabs: [tab] };
    rows.push(entry);
    if (group) groupedRows.set(group.id, entry);
  }
  return rows;
});

function store(next: TabGroup[]) {
  groups.value = next;
  try {
    localStorage.setItem(storageKey, JSON.stringify(next));
    storageError.value = false;
  } catch {
    storageError.value = true;
  }
}

function openEditor(group?: TabGroup) {
  draft.value = group
    ? {
        ...group,
        tabs: props.categories
          .filter((tab) => group.tabs.includes(tab.id))
          .map((tab) => tab.id),
      }
    : { id: "", name: "", tabs: [], collapsed: false };
}

function saveGroup() {
  const current = draft.value;
  if (!current?.name.trim()) return;
  const validIds = new Set(props.categories.map((tab) => tab.id));
  const tabs = current.tabs.filter((id) => validIds.has(id));
  if (!tabs.length) return;
  const next = {
    ...current,
    id: current.id || crypto.randomUUID(),
    name: current.name.trim(),
    tabs,
  };
  store([
    ...groups.value
      .filter((group) => group.id !== next.id)
      .map((group) => ({
        ...group,
        tabs: group.tabs.filter((id) => validIds.has(id) && !tabs.includes(id)),
      }))
      .filter((group) => group.tabs.length),
    next,
  ]);
  draft.value = null;
}

function ungroup() {
  store(groups.value.filter((group) => group.id !== draft.value?.id));
  draft.value = null;
}

function toggle(group: TabGroup) {
  store(
    groups.value.map((entry) =>
      entry.id === group.id ? { ...entry, collapsed: !entry.collapsed } : entry,
    ),
  );
}
</script>

<template>
  <nav class="task-group-chips" aria-label="할 일 그룹">
    <button
      type="button"
      :aria-pressed="selected === 'all'"
      @click="emit('select', 'all')"
    >
      전체
    </button>
    <button
      type="button"
      :aria-pressed="selected === 'none'"
      @click="emit('select', 'none')"
    >
      <i class="group-dot" aria-hidden="true"></i>미분류
    </button>
    <template v-for="entry in entries" :key="entry.id">
      <div
        v-if="entry.group"
        class="task-category-tab-group"
        :style="{ '--task-tab-group-color': entry.tabs[0]?.color }"
      >
        <div class="task-category-tab-group-actions">
          <button
            type="button"
            class="task-category-tab-toggle"
            :class="{
              'has-selected-tab':
                entry.group.collapsed &&
                entry.tabs.some((tab) => tab.id === selected),
            }"
            :aria-expanded="!entry.group.collapsed"
            :aria-controls="'task-category-tabs-' + entry.id"
            @click="toggle(entry.group)"
          >
            <ChevronRight :size="14" aria-hidden="true" />
            <span>{{ entry.group.name }}</span>
            <span
              v-if="entry.group.collapsed"
              class="task-category-tab-count"
              >{{ entry.tabs.length }}</span
            >
          </button>
          <IconButton
            name="more"
            :label="entry.group.name + ' 탭 그룹 설정'"
            @click="openEditor(entry.group)"
          />
        </div>
        <div
          v-show="!entry.group.collapsed"
          :id="'task-category-tabs-' + entry.id"
          class="task-category-tab-members"
        >
          <button
            v-for="tab in entry.tabs"
            :key="tab.id"
            type="button"
            :aria-pressed="selected === tab.id"
            @click="emit('select', tab.id)"
          >
            <i
              class="group-dot"
              :style="{ background: tab.color }"
              aria-hidden="true"
            ></i
            >{{ tab.name }}
          </button>
        </div>
      </div>
      <button
        v-else
        type="button"
        :aria-pressed="selected === entry.id"
        @click="emit('select', entry.id)"
      >
        <i
          class="group-dot"
          :style="{ background: entry.tabs[0]?.color }"
          aria-hidden="true"
        ></i
        >{{ entry.tabs[0]?.name }}
      </button>
    </template>
    <IconButton
      v-if="categories.length"
      class="task-category-tab-add"
      name="add"
      label="탭 그룹 만들기"
      @click="openEditor()"
    />
    <p
      v-if="storageError"
      class="muted task-category-tab-warning"
      role="status"
    >
      이 브라우저에 탭 그룹을 저장할 수 없습니다.
    </p>
  </nav>

  <OverlayPanel
    v-if="draft"
    :title="draft.id ? '탭 그룹 설정' : '탭 그룹 만들기'"
    @close="draft = null"
  >
    <form class="task-category-tab-form" @submit.prevent="saveGroup">
      <label for="task-tab-group-name">이름</label>
      <input
        id="task-tab-group-name"
        v-model="draft.name"
        required
        maxlength="60"
        autofocus
      />
      <fieldset>
        <legend>묶을 분류 탭</legend>
        <label v-for="tab in categories" :key="tab.id">
          <input v-model="draft.tabs" type="checkbox" :value="tab.id" />
          <span>{{ tab.name }}</span>
          <small
            v-if="
              tabOwners.has(tab.id) && tabOwners.get(tab.id)?.id !== draft.id
            "
            class="muted"
          >
            {{ tabOwners.get(tab.id)?.name }}
          </small>
        </label>
      </fieldset>
      <div class="toolbar">
        <button v-if="draft.id" type="button" class="quiet" @click="ungroup">
          묶음 해제
        </button>
        <button
          type="submit"
          :disabled="!draft.name.trim() || !draft.tabs.length"
        >
          저장
        </button>
      </div>
    </form>
  </OverlayPanel>
</template>
