<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, shallowReactive } from 'vue'
import { useUpdateBlocker } from './pwa'
import { onBeforeRouteLeave } from 'vue-router'
import { api, ApiError, type TaskAction, type TaskItem, type TaskWorkspace, type User } from './api'
import { filterTasks, movedIds, TaskCommands, type CompletionFilter, type TaskSort } from './taskWorkspace'
defineProps<{ user: User }>()
const emit = defineEmits<{ 'session-expired': [] }>()
const board = ref<TaskWorkspace>({ version: 1, tasks: [], groups: [] })
const loaded = ref(false), busy = ref(false), error = ref(''), notice = ref('')
const selectedGroup = ref('all'), filter = ref<CompletionFilter>('open'), sort = ref<TaskSort>('manual')
const editorId = ref<string | null>(null), editorVersion = ref(1), conflict = ref(false)
const form = reactive({ title: '', notes: '', group_id: '', priority: 0, completed: false })
const groupId = ref<string | null>(null), groupName = ref(''), groupVersion = ref(1), groupConflict = ref(false)
const commands = shallowReactive(new TaskCommands(api.taskAction))
let alive = true
const taskDirty = computed(() => editorId.value !== null || !!form.title || !!form.notes || form.priority !== 0 || form.completed)
const groupDirty = computed(() => groupId.value !== null || !!groupName.value)
const hasPending = computed(() => !!commands.pending)
const unresolved = computed(() => hasPending.value && !busy.value)
useUpdateBlocker('할 일·그룹 편집',computed(()=>busy.value||taskDirty.value||groupDirty.value||hasPending.value))
const mutationBlocked = computed(() => busy.value || !loaded.value || unresolved.value)
const otherBlocked = computed(() => mutationBlocked.value || taskDirty.value || groupDirty.value)
const visible = computed(() => filterTasks(board.value.tasks, selectedGroup.value, filter.value, sort.value))
const openCount = computed(() => board.value.tasks.filter(t => !t.completed).length)
const groupTitle = computed(() => selectedGroup.value === 'all' ? '전체 할 일' : selectedGroup.value === 'none' ? '미분류' : board.value.groups.find(g => g.id === selectedGroup.value)?.name ?? '할 일')
const priorities = ['없음', '낮음', '보통', '높음']
function report(e: unknown) {
  if (!alive) return
  error.value = e instanceof Error ? e.message : '할 일 요청에 실패했습니다.'
  if (e instanceof ApiError && (e.status === 401 || e.status === 403)) emit('session-expired')
}
function setBoard(value: TaskWorkspace) {
  board.value = value; loaded.value = true
  if (!taskDirty.value && form.group_id && !value.groups.some(g => g.id === form.group_id)) form.group_id = ''
  if (!['all', 'none'].includes(selectedGroup.value) && !value.groups.some(g => g.id === selectedGroup.value)) selectedGroup.value = 'none'
}
async function reload() {
  if (busy.value) return
  busy.value = true; error.value = ''
  try { const value = await api.tasks(); if (alive) setBoard(value) } catch (e) { report(e) }
  finally { busy.value = false }
}
function resetTask() {
  editorId.value = null; conflict.value = false
  Object.assign(form, { title: '', notes: '', group_id: ['all', 'none'].includes(selectedGroup.value) ? '' : selectedGroup.value, priority: 0, completed: false })
}
function resetGroup() { groupId.value = null; groupName.value = ''; groupConflict.value = false }
function finish(action: TaskAction) {
  if (action.type === 'create_task' || action.type === 'edit_task') resetTask()
  if (action.type === 'create_group' || action.type === 'rename_group') resetGroup()
  const messages: Record<TaskAction['type'], string> = { create_task: '할 일을 추가했습니다.', edit_task: '할 일을 수정했습니다.', complete_task: action.type === 'complete_task' && action.completed ? '완료로 표시했습니다. 완료 보기에서 확인할 수 있습니다.' : '미완료로 되돌렸습니다.', delete_task: '할 일을 삭제했습니다.', create_group: '그룹을 추가했습니다.', rename_group: '그룹 이름을 수정했습니다.', delete_group: '그룹을 삭제하고 할 일을 미분류로 옮겼습니다.', order_tasks: '할 일 표시 순서를 저장했습니다.', order_groups: '그룹 표시 순서를 저장했습니다.' }
  notice.value = messages[action.type]
}
async function failure(e: unknown) {
  report(e)
  if (e instanceof ApiError && (e.status === 409 || e.status === 404)) {
    if (editorId.value) conflict.value = true
    if (groupId.value) groupConflict.value = true
    try { const value = await api.tasks(); if (alive) setBoard(value) } catch { /* Keep the original error and draft. */ }
  }
}
async function act(action: TaskAction, version = board.value.version) {
  if (mutationBlocked.value) return
  busy.value = true; error.value = ''; notice.value = ''
  try { const value = await commands.start(action, version); if (alive) { setBoard(value); finish(action) } }
  catch (e) { await failure(e) }
  finally { busy.value = false }
}
async function retry() {
  const pending = commands.pending
  if (!pending || busy.value) return
  busy.value = true; error.value = ''
  try { const value = await commands.retry(); if (alive) { setBoard(value); finish(pending.action) } }
  catch (e) { await failure(e) }
  finally { busy.value = false }
}
async function saveTask() {
  const content = { title: form.title, notes: form.notes, group_id: form.group_id || null, priority: Number(form.priority) }
  if (editorId.value) await act({ type: 'edit_task', id: editorId.value, ...content, completed: form.completed }, editorVersion.value)
  else await act({ type: 'create_task', ...content })
}
function editTask(task: TaskItem) {
  if (otherBlocked.value) return
  editorId.value = task.id; editorVersion.value = board.value.version; conflict.value = false
  Object.assign(form, { title: task.title, notes: task.notes, group_id: task.group_id ?? '', priority: task.priority, completed: task.completed })
  document.getElementById('task-editor')?.scrollIntoView({ behavior: 'smooth', block: 'start' })
}
function latestTask() {
  const task = board.value.tasks.find(t => t.id === editorId.value)
  if (!confirm('입력 중인 내용을 최신 서버 내용으로 바꿀까요? 현재 입력은 사라집니다.')) return
  if (!task) { resetTask(); return }
  editorVersion.value = board.value.version; conflict.value = false
  Object.assign(form, { title: task.title, notes: task.notes, group_id: task.group_id ?? '', priority: task.priority, completed: task.completed })
}
function selectGroup(id: string) {
  selectedGroup.value = id
  if (!taskDirty.value) form.group_id = ['all', 'none'].includes(id) ? '' : id
}
function editGroup(id: string) {
  if (otherBlocked.value) return
  groupId.value = id; groupName.value = board.value.groups.find(g => g.id === id)?.name ?? ''
  groupVersion.value = board.value.version; groupConflict.value = false
}
function latestGroup() {
  if (!confirm('입력 중인 그룹 이름을 최신 내용으로 바꿀까요?')) return
  const group = board.value.groups.find(g => g.id === groupId.value)
  if (!group) { resetGroup(); return }
  groupName.value = group.name; groupVersion.value = board.value.version; groupConflict.value = false
}
async function saveGroup() {
  if (groupId.value) await act({ type: 'rename_group', id: groupId.value, name: groupName.value }, groupVersion.value)
  else await act({ type: 'create_group', name: groupName.value })
}
async function complete(task: TaskItem, event: Event) {
  await act({ type: 'complete_task', id: task.id, completed: !task.completed })
  if (alive) (event.target as HTMLInputElement).checked = board.value.tasks.find(t => t.id === task.id)?.completed ?? task.completed
}
async function deleteTask(task: TaskItem) {
  if (otherBlocked.value || !confirm(`“${task.title}” 할 일을 삭제할까요? 되돌릴 수 없습니다.`)) return
  await act({ type: 'delete_task', id: task.id })
}
async function deleteGroup(id: string, name: string) {
  if (otherBlocked.value || !confirm(`“${name}” 그룹을 삭제할까요? 할 일은 삭제하지 않고 미분류로 옮깁니다.`)) return
  await act({ type: 'delete_group', id })
}
async function moveTask(id: string, direction: -1 | 1) {
  if (otherBlocked.value || sort.value !== 'manual') return
  const ids = movedIds(board.value.tasks, visible.value, id, direction)
  if (ids) await act({ type: 'order_tasks', ids })
}
async function moveGroup(id: string, direction: -1 | 1) {
  if (otherBlocked.value) return
  const ids = movedIds(board.value.groups, board.value.groups, id, direction)
  if (ids) await act({ type: 'order_groups', ids })
}
function beforeUnload(event: BeforeUnloadEvent) { if (taskDirty.value || groupDirty.value || hasPending.value) event.preventDefault() }
onBeforeRouteLeave(() => !(taskDirty.value || groupDirty.value || hasPending.value) || confirm('저장하지 않은 입력이나 확인하지 못한 요청이 있습니다. 이 화면을 떠날까요?'))
onMounted(async () => { window.addEventListener('beforeunload', beforeUnload); await reload() })
onBeforeUnmount(() => { alive = false; window.removeEventListener('beforeunload', beforeUnload) })
</script>

<template>
  <main class="task-workspace">
    <header class="file-heading"><div><p class="eyebrow">내 할 일</p><h1>할 일</h1><p class="muted">그룹으로 나누고 중요한 일부터 정리하세요.</p></div><button class="quiet" :disabled="busy || unresolved" @click="reload">새로고침</button></header>
    <p v-if="error" class="admin-error" role="alert">{{ error }}</p><p v-if="notice" class="save-notice" role="status">{{ notice }}</p>
    <div v-if="unresolved" class="task-conflict" role="alert"><p>요청 결과를 확인하지 못했습니다. 같은 요청을 재확인하면 중복 적용을 막을 수 있습니다.</p><button :disabled="busy" @click="retry">{{ busy ? '확인 중…' : '같은 요청 재확인' }}</button></div>
    <p v-if="!loaded && busy" role="status">할 일을 불러오는 중입니다.</p>
    <div v-if="loaded" class="task-overview"><span>미완료 <strong>{{ openCount }}</strong></span><span>완료 <strong>{{ board.tasks.length - openCount }}</strong></span><span>그룹 <strong>{{ board.groups.length }}</strong></span></div>
    <div v-if="loaded" class="task-layout">
      <aside class="task-sidebar" aria-label="할 일 그룹"><h2>그룹</h2>
        <button class="group-filter" :class="{ selected: selectedGroup === 'all' }" @click="selectGroup('all')">전체 할 일 <span>{{ board.tasks.length }}</span></button>
        <button class="group-filter" :class="{ selected: selectedGroup === 'none' }" @click="selectGroup('none')">미분류 <span>{{ board.tasks.filter(t => !t.group_id).length }}</span></button>
        <ul class="task-groups"><li v-for="(group, index) in board.groups" :key="group.id">
          <button class="group-filter" :class="{ selected: selectedGroup === group.id }" @click="selectGroup(group.id)">{{ group.name }} <span>{{ board.tasks.filter(t => t.group_id === group.id).length }}</span></button>
          <div class="group-tools"><button class="quiet" :aria-label="`${group.name} 그룹 위로`" :disabled="otherBlocked || index === 0" @click="moveGroup(group.id, -1)">↑</button><button class="quiet" :aria-label="`${group.name} 그룹 아래로`" :disabled="otherBlocked || index === board.groups.length - 1" @click="moveGroup(group.id, 1)">↓</button><button class="quiet" :disabled="otherBlocked" @click="editGroup(group.id)">이름 수정</button><button class="quiet danger" :disabled="otherBlocked" @click="deleteGroup(group.id, group.name)">삭제</button></div>
        </li></ul>
        <form class="group-form" @submit.prevent="saveGroup"><label for="group-name">{{ groupId ? '그룹 이름 수정' : '새 그룹' }}</label><input id="group-name" v-model="groupName" required maxlength="100" :disabled="mutationBlocked || taskDirty"><div class="task-form-actions"><button :disabled="mutationBlocked || taskDirty || groupConflict || !groupName.trim()">{{ groupId ? '이름 저장' : '그룹 추가' }}</button><button v-if="groupDirty" type="button" class="quiet" :disabled="mutationBlocked" @click="resetGroup">취소</button></div><button v-if="groupConflict" type="button" class="quiet" @click="latestGroup">최신 그룹 이름 불러오기</button></form>
      </aside>
      <section class="task-content">
        <form id="task-editor" class="task-editor" @submit.prevent="saveTask"><h2>{{ editorId ? '할 일 수정' : '새 할 일' }}</h2>
          <label for="task-title">제목</label><input id="task-title" v-model="form.title" required maxlength="200" :disabled="mutationBlocked || groupDirty" placeholder="무엇을 해야 하나요?">
          <label for="task-notes">상세 내용 <span class="muted">선택</span></label><textarea id="task-notes" v-model="form.notes" rows="3" maxlength="2000" :disabled="mutationBlocked || groupDirty" />
          <div class="task-form-options"><label>그룹<select v-model="form.group_id" :disabled="mutationBlocked || groupDirty"><option value="">미분류</option><option v-for="group in board.groups" :key="group.id" :value="group.id">{{ group.name }}</option></select></label><label>우선순위<select v-model.number="form.priority" :disabled="mutationBlocked || groupDirty"><option v-for="(label, priority) in priorities" :key="priority" :value="priority">{{ label }}</option></select></label></div>
          <label v-if="editorId" class="task-completed-input"><input v-model="form.completed" type="checkbox" :disabled="mutationBlocked || groupDirty">완료한 할 일</label>
          <div class="task-form-actions"><button :disabled="mutationBlocked || groupDirty || conflict || !form.title.trim()">{{ busy ? '저장 중…' : editorId ? '변경 저장' : '할 일 추가' }}</button><button v-if="taskDirty" type="button" class="quiet" :disabled="mutationBlocked" @click="resetTask">{{ editorId ? '수정 취소' : '입력 지우기' }}</button></div>
          <div v-if="conflict" class="task-conflict"><p>입력은 보존했습니다. 최신 목록과 비교한 뒤 다시 편집하세요.</p><button type="button" class="quiet" :disabled="busy" @click="latestTask">최신 내용 불러오기</button></div>
        </form>
        <header class="task-list-heading"><h2>{{ groupTitle }}</h2><div class="task-list-filters"><label>상태<select v-model="filter"><option value="open">미완료</option><option value="done">완료</option><option value="all">전체</option></select></label><label>정렬<select v-model="sort"><option value="manual">수동 순서</option><option value="priority">우선순위순</option></select></label></div></header>
        <p v-if="taskDirty || groupDirty" class="muted task-hint">입력을 저장하거나 취소한 뒤 다른 항목을 변경할 수 있습니다.</p>
        <div v-if="!visible.length" class="files-empty"><h3>{{ filter === 'done' ? '완료한 할 일이 없습니다' : '표시할 할 일이 없습니다' }}</h3><p>{{ filter === 'open' ? '새 할 일을 추가하거나 다른 그룹을 선택해 보세요.' : '상태 필터를 바꾸면 다른 할 일을 볼 수 있습니다.' }}</p></div>
        <ul v-else class="task-items"><li v-for="(task, index) in visible" :key="task.id" :class="{ completed: task.completed }">
          <input type="checkbox" :checked="task.completed" :aria-label="`${task.title} ${task.completed ? '미완료로 변경' : '완료로 변경'}`" :disabled="otherBlocked" @change="complete(task, $event)">
          <div class="task-item-body"><h3>{{ task.title }}</h3><p v-if="task.notes" class="task-notes">{{ task.notes }}</p><div class="task-tags"><span>{{ board.groups.find(g => g.id === task.group_id)?.name ?? '미분류' }}</span><span v-if="task.priority" :class="{ 'task-high': task.priority === 3 }">우선순위 {{ priorities[task.priority] }}</span></div></div>
          <div class="task-item-actions"><button class="quiet" :disabled="otherBlocked" @click="editTask(task)">수정</button><button class="quiet danger" :disabled="otherBlocked" @click="deleteTask(task)">삭제</button><template v-if="sort === 'manual'"><button class="quiet" :aria-label="`${task.title} 위로`" :disabled="otherBlocked || index === 0" @click="moveTask(task.id, -1)">↑</button><button class="quiet" :aria-label="`${task.title} 아래로`" :disabled="otherBlocked || index === visible.length - 1" @click="moveTask(task.id, 1)">↓</button></template></div>
        </li></ul>
      </section>
    </div>
  </main>
</template>
