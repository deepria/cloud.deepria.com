<script setup lang="ts">
import IconButton from "./IconButton.vue";
import PreferenceSyncStatus from "./PreferenceSyncStatus.vue";
import { ref, computed } from "vue";
import {
  snippetExamples,
  type Snippet,
  type useSnippetPreference,
} from "./snippets";
const { preferences } = defineProps<{
  preferences: ReturnType<typeof useSnippetPreference>;
}>();
const emit = defineEmits<{
  insert: [text: string];
  editing: [value: boolean];
}>();
const {
  value: items,
  ready,
  busy,
  error,
  conflict,
  refresh,
  resolve,
} = preferences;
const manage = ref(false),
  editing = ref<string | null>(null),
  name = ref(""),
  text = ref("");
const selected = computed(() =>
  editing.value === "new" ? "문법 추가" : "문법 수정",
);
function edit(item?: Snippet) {
  editing.value = item?.id ?? "new";
  name.value = item?.name ?? "";
  text.value = item?.text ?? "";
  emit("editing", true);
}
function cancel() {
  editing.value = null;
  emit("editing", false);
}
async function save() {
  if (!ready.value || !name.value.trim() || !text.value.trim()) return;
  const next =
    editing.value === "new"
      ? [
          ...items.value,
          {
            id: crypto.randomUUID(),
            name: name.value.trim(),
            text: text.value,
          },
        ]
      : items.value.map((s) =>
          s.id === editing.value
            ? { ...s, name: name.value.trim(), text: text.value }
            : s,
        );
  if (await preferences.save(next)) cancel();
}
async function remove(item: Snippet) {
  if (
    !ready.value ||
    !confirm(`“${item.name}” 문법을 삭제할까요? 메모 내용은 유지됩니다.`)
  )
    return;
  await preferences.save(items.value.filter((s) => s.id !== item.id));
}
</script>
<template>
  <PreferenceSyncStatus
    label="개인 템플릿"
    :busy="busy"
    :conflict="conflict"
    :error="error"
    @retry="refresh"
    @resolve="resolve"
  />
  <form v-if="editing" class="snippet-form" @submit.prevent="save">
    <h3>{{ selected }}</h3>
    <label>이름<input v-model="name" required maxlength="80" /></label
    ><label
      >Markdown 원문<textarea
        v-model="text"
        required
        maxlength="10000"
        rows="7"
      />
    </label>
    <div class="toolbar">
      <IconButton
        primary
        type="submit"
        label="저장"
        name="save"
        :disabled="!ready"
      />
      <IconButton label="취소" name="close" @click="cancel" />
    </div>
  </form>
  <template v-else
    ><div class="toolbar">
      <IconButton
        :label="manage ? '관리 완료' : '관리'"
        :name="manage ? 'done' : 'settings'"
        @click="manage = !manage"
      />
      <IconButton
        primary
        name="add"
        label="문법 추가"
        :disabled="!ready || items.length >= 500"
        @click="edit()"
      />
    </div>
    <ul class="snippet-list">
      <li v-for="item in items" :key="item.id">
        <button class="snippet-insert quiet" @click="emit('insert', item.text)">
          <strong>{{ item.name }}</strong
          ><code>{{ item.text }}</code>
        </button>
        <div v-if="manage" class="toolbar">
          <IconButton
            :label="item.name + ' 수정'"
            :disabled="!ready"
            name="edit"
            @click="edit(item)"
          />
          <IconButton
            :label="item.name + ' 삭제'"
            :disabled="!ready"
            name="delete"
            class="danger"
            @click="remove(item)"
          />
        </div>
      </li>
    </ul>
    <section v-if="!manage" class="snippet-examples" aria-label="Markdown 예시">
      <h3>Markdown 예시</h3>
      <details v-for="group in snippetExamples" :key="group.name">
        <summary>{{ group.name }}</summary>
        <ul class="snippet-list">
          <li v-for="item in group.items" :key="item.name">
            <button
              type="button"
              class="snippet-insert quiet"
              @click="emit('insert', item.text)"
            >
              <strong>{{ item.name }}</strong>
              <code>{{ item.text }}</code>
            </button>
          </li>
        </ul>
      </details>
    </section>
  </template>
</template>
