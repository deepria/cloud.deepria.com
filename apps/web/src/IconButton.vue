<script setup lang="ts">
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ArrowUpDown,
  Check,
  CodeXml,
  Download,
  Ellipsis,
  FolderTree,
  LogOut,
  Maximize2,
  PanelLeft,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  Settings2,
  Trash2,
  Upload,
  X,
} from "@lucide/vue";

const icons = {
  menu: FolderTree,
  code: CodeXml,
  upload: Upload,
  sort: ArrowUpDown,
  close: X,
  transfer: ArrowUpDown,
  edit: Pencil,
  delete: Trash2,
  save: Save,
  add: Plus,
  refresh: RefreshCw,
  more: Ellipsis,
  logout: LogOut,
  up: ArrowUp,
  down: ArrowDown,
  left: ArrowLeft,
  right: ArrowRight,
  download: Download,
  settings: Settings2,
  focus: Maximize2,
  list: PanelLeft,
  done: Check,
};
withDefaults(
  defineProps<{
    label: string;
    name?: keyof typeof icons;
    primary?: boolean;
    type?: "submit" | "button";
  }>(),
  { name: "menu", type: "button" },
);
</script>
<template>
  <button
    :type="type"
    class="icon-button"
    :class="{ quiet: !primary }"
    :aria-label="label"
    :title="label"
  >
    <component :is="icons[name]" :size="20" aria-hidden="true" />
  </button>
</template>
