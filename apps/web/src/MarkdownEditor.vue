<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, watch } from "vue";
import { EditorState, Compartment } from "@codemirror/state";
import {
  EditorView,
  keymap,
  drawSelection,
  highlightActiveLine,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { liveMarkdown } from "./liveMarkdown";
const props = defineProps<{ modelValue: string; disabled?: boolean }>();
const emit = defineEmits<{ "update:modelValue": [value: string] }>();
const host = ref<HTMLDivElement>();
const editable = new Compartment();
let view: EditorView | undefined;
onMounted(() => {
  view = new EditorView({
    parent: host.value,
    state: EditorState.create({
      doc: props.modelValue,
      extensions: [
        history(),
        drawSelection(),
        highlightActiveLine(),
        keymap.of([...defaultKeymap, ...historyKeymap]),
        markdown({ base: markdownLanguage }),
        liveMarkdown,
        EditorView.lineWrapping,
        editable.of(EditorState.readOnly.of(!!props.disabled)),
        EditorView.contentAttributes.of({
          "aria-label": "메모 내용 Markdown 편집",
          role: "textbox",
          "aria-multiline": "true",
        }),
        EditorState.transactionFilter.of((tr) =>
          tr.newDoc.length > 100000 ? [] : tr,
        ),
        EditorView.updateListener.of((update) => {
          if (update.docChanged)
            emit("update:modelValue", update.state.doc.toString());
        }),
        EditorView.theme(
          {
            "&": { backgroundColor: "transparent", color: "var(--text)" },
            ".cm-content": {
              fontFamily: "inherit",
              padding: "1rem 0",
              minHeight: "44vh",
            },
            ".cm-line": { padding: "0 .6rem", lineHeight: "1.95" },
            ".cm-cursor": { borderLeftColor: "var(--accent)" },
            ".cm-activeLine": { backgroundColor: "var(--selected)" },
            "&.cm-focused": { outline: "none" },
            ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": {
              backgroundColor: "var(--selection)",
            },
          },
          { dark: true },
        ),
      ],
    }),
  });
});
watch(
  () => props.modelValue,
  (value) => {
    if (view && value !== view.state.doc.toString())
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: value },
      });
  },
);
watch(
  () => props.disabled,
  (value) =>
    view?.dispatch({
      effects: editable.reconfigure(EditorState.readOnly.of(!!value)),
    }),
);
function insert(text: string) {
  if (!view || props.disabled) return;
  const { from, to } = view.state.selection.main;
  view.dispatch({
    changes: { from, to, insert: text },
    selection: { anchor: from + text.length },
    scrollIntoView: true,
    userEvent: "input",
  });
  view.focus();
}
defineExpose({ insert });
onBeforeUnmount(() => view?.destroy());
</script>
<template><div ref="host" class="markdown-editor" /></template>
