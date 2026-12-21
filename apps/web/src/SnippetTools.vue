<script setup lang="ts">
import IconButton from "./IconButton.vue";
import { ref, computed } from "vue";
import {
  readSnippets,
  saveSnippets,
  snippetExamples,
  type Snippet,
} from "./snippets";
const props = defineProps<{ userId: string }>();
const emit = defineEmits<{
  insert: [text: string];
  editing: [value: boolean];
}>();
const items = ref(readSnippets(props.userId)),
  manage = ref(false),
  editing = ref<string | null>(null),
  name = ref(""),
  text = ref(""),
  error = ref("");
const selected = computed(() =>
  editing.value === "new" ? "문법 추가" : "문법 수정",
);
function edit(item?: Snippet) {
  editing.value = item?.id ?? "new";
  name.value = item?.name ?? "";
  text.value = item?.text ?? "";
  error.value = "";
  emit("editing", true);
}
function cancel() {
  editing.value = null;
  emit("editing", false);
}
function save() {
  if (!name.value.trim() || !text.value.trim()) return;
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
  if (!saveSnippets(props.userId, next)) {
    error.value = "브라우저에 저장할 수 없습니다. 입력을 유지했습니다.";
    return;
  }
  items.value = next;
  cancel();
}
function remove(item: Snippet) {
  if (!confirm(`“${item.name}” 문법을 삭제할까요? 메모 내용은 유지됩니다.`))
    return;
  const next = items.value.filter((s) => s.id !== item.id);
  if (saveSnippets(props.userId, next)) items.value = next;
  else error.value = "삭제를 저장할 수 없습니다.";
}
</script>
<template>
  <p class="muted compact-note">
    이 계정의 문법을 현재 브라우저에 보관합니다. 기기 간 동기화는 지원하지
    않습니다.
  </p>
  <p v-if="error" role="alert">{{ error }}</p>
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
      <IconButton primary type="submit" label="저장" name="save" />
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
        :disabled="items.length >= 100"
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
            name="edit"
            @click="edit(item)"
          />
          <IconButton
            :label="item.name + ' 삭제'"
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
