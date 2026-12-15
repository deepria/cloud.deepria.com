<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import { api, ApiError, type CloudFile, type StorageUsage, type User } from './api'
import { refreshFileRows } from './fileDeletion'
import { formatBytes, formatLimit } from './storageLimits'
import { cancelUpload, fingerprint, forgetUpload, MAX_FILE_BYTES, savedUploads, sendUpload, type SavedUpload } from './fileUploads'

const props = defineProps<{ user: User }>()
const emit = defineEmits<{ 'session-expired': [] }>()
const files = ref<CloudFile[]>([])
const usage = ref<StorageUsage>()
const cursor = ref<string | null>(null)
const loading = ref(false)
const error = ref('')
const notice = ref('')
const selected = ref<File>()
const activeRecord = ref<SavedUpload>()
const stage = ref<'idle' | 'fingerprint' | 'uploading' | 'paused' | 'verifying' | 'ready' | 'error'>('idle')
const transferred = ref(0)
const checked = ref(0)
const working = ref(false)
const busy = computed(() => working.value)
const percent = computed(() => selected.value?.size ? Math.floor((stage.value === 'fingerprint' ? checked.value : transferred.value) * 100 / selected.value.size) : 0)
const cancellation = ref('')
const deleting = ref('')
const localRecords = ref(savedUploads(props.user.id))
let controller: AbortController | undefined
let alive = true
let refreshTimer: ReturnType<typeof setTimeout> | undefined
let polling = false
let pollOffset = 0
const states: Record<string, string> = { pending: '업로드 대기', uploading: '업로드 중·재개 대기', verifying: '검증 중', ready: '사용 가능', failed: '검증 실패', deleting: '삭제 중' }
const stageLabel = computed(() => ({ idle: '업로드 준비', fingerprint: '파일 확인 중', uploading: '업로드 중', paused: '일시정지', verifying: '서버 검증 중', ready: '업로드 완료', error: '업로드 중단' })[stage.value])

function report(e: unknown) {
  if (!alive) return
  error.value = e instanceof Error ? e.message : '파일 요청에 실패했습니다.'
  if (e instanceof ApiError && (e.status === 401 || e.status === 403)) emit('session-expired')
}
function recordsChanged() { localRecords.value = savedUploads(props.user.id) }
async function load(more = false) {
  if (loading.value || !alive) return
  loading.value = true
  try {
    const [page, storage] = await Promise.all([api.files(more ? cursor.value : null), api.storageUsage()])
    if (!alive) return
    files.value = more ? [...files.value, ...page.items.filter(f => !files.value.some(old => old.id === f.id))] : page.items
    cursor.value = page.next_cursor; usage.value = storage
  } catch (e) { report(e) }
  finally { loading.value = false }
}
function choose(event: Event) {
  if (busy.value) return
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  error.value = ''; notice.value = ''
  if (file.size > MAX_FILE_BYTES) { error.value = '파일당 최대 크기는 10 GiB입니다.'; return }
  if (!file.name.trim() || (/[/\\]/.test(file.name) || [...file.name].some(c => c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127)) || [...file.name].length > 255) { error.value = '지원하지 않는 파일 이름입니다.'; return }
  selected.value = file; activeRecord.value = undefined
  transferred.value = 0; checked.value = 0; stage.value = 'idle'
}
async function upload() {
  if (!selected.value || busy.value) return
  const file = selected.value
  working.value = true
  controller = new AbortController()
  const signal = controller.signal
  error.value = ''; notice.value = ''
  try {
    let record = activeRecord.value
    if (!record) {
      stage.value = 'fingerprint'
      const identity = await fingerprint(file, signal, n => { if (alive) checked.value = n })
      record = savedUploads(props.user.id).find(r => r.name === file.name && r.size === file.size && r.fingerprint === identity)
        ?? { key: crypto.randomUUID(), fingerprint: identity, name: file.name, size: file.size }
      if (!alive) return
      activeRecord.value = record
    }
    stage.value = 'uploading'
    let firstPosition = true
    const id = await sendUpload(props.user.id, file, record, signal, n => {
      if (!alive) return
      transferred.value = n
      if (firstPosition) { firstPosition = false; recordsChanged(); void load() }
    })
    if (!alive) return
    stage.value = 'verifying'; recordsChanged()
    await load()
    await checkCurrent(id)
  } catch (e) {
    if (!alive) return
    stage.value = signal.aborted ? 'paused' : 'error'
    if (!signal.aborted) report(e)
  } finally {
    if (alive) { recordsChanged(); await load(); working.value = false }
  }
}
function pause() { controller?.abort() }
async function checkCurrent(id: string) {
  const file = await api.file(id)
  if (!alive || activeRecord.value?.fileId !== id) return
  if (file.status === 'ready') {
    stage.value = 'ready'; notice.value = '업로드와 서버 검증이 완료됐습니다.'
    if (activeRecord.value) forgetUpload(props.user.id, activeRecord.value.key)
    recordsChanged()
  } else if (file.status === 'failed') {
    stage.value = 'error'; error.value = '서버 파일 검증에 실패했습니다. 파일을 다시 업로드하기 전에 상태를 확인해 주세요.'
  }
}
async function poll() {
  if (polling || !alive) return
  polling = true
  try {
    if (!busy.value && stage.value === 'verifying' && activeRecord.value?.fileId) await checkCurrent(activeRecord.value.fileId)
    if (!busy.value) {
      const pending = files.value.filter(f => ['pending', 'uploading', 'verifying', 'deleting'].includes(f.status))
      if (pending.length) {
        if (pollOffset >= pending.length) pollOffset = 0
        const batch = pending.slice(pollOffset, pollOffset + 30)
        pollOffset += batch.length
        const fresh = await refreshFileRows(batch, api.file)
        if (alive) {
          const checkedIds = new Set(batch.map(f => f.id))
          const deleted = pending.filter(f => f.status === 'deleting' && checkedIds.has(f.id) && !fresh.some(n => n.id === f.id))
          files.value = files.value.filter(f => !checkedIds.has(f.id) || fresh.some(n => n.id === f.id)).map(f => fresh.find(n => n.id === f.id) ?? f)
          if (deleted.length) {
            notice.value = '파일 삭제가 완료됐습니다. 저장 공간 사용량을 갱신합니다.'
            for (const file of deleted) clearLocalFile(file.id)
          }
          usage.value = await api.storageUsage()
          for (const file of fresh.filter(f => f.status === 'ready')) {
            for (const record of savedUploads(props.user.id).filter(r => r.fileId === file.id)) forgetUpload(props.user.id, record.key)
          }
          recordsChanged()
        }
      }
    }
  } catch (e) { report(e) }
  finally { polling = false; if (alive) refreshTimer = setTimeout(poll, 4000) }
}
async function cancel(file: CloudFile) {
  if (busy.value || cancellation.value || deleting.value) return
  if (!confirm(`“${file.original_name}” 업로드를 취소할까요? 전송된 데이터가 제거되고 예약 용량이 반환됩니다.`)) return
  cancellation.value = file.id; error.value = ''; notice.value = ''
  try {
    await cancelUpload(file.upload_id, new AbortController().signal)
    if (!alive) return
    for (const record of savedUploads(props.user.id).filter(r => r.fileId === file.id)) forgetUpload(props.user.id, record.key)
    if (activeRecord.value?.fileId === file.id) { activeRecord.value = undefined; selected.value = undefined; stage.value = 'idle' }
    recordsChanged(); notice.value = '업로드를 취소했습니다.'
    await load()
  } catch (e) { report(e) }
  finally { cancellation.value = '' }
}
function clearLocalFile(id: string) {
  for (const record of savedUploads(props.user.id).filter(r => r.fileId === id)) forgetUpload(props.user.id, record.key)
  if (activeRecord.value?.fileId === id) { activeRecord.value = undefined; selected.value = undefined; stage.value = 'idle' }
  recordsChanged()
}
async function deleteFile(file: CloudFile) {
  if (busy.value || cancellation.value || deleting.value) return
  if (file.status !== 'deleting' && !confirm(`“${file.original_name}” 파일을 영구 삭제할까요? 삭제하면 복구할 수 없습니다.`)) return
  deleting.value = file.id; error.value = ''; notice.value = ''
  try {
    const result = await api.deleteFile(file.id)
    if (!alive) return
    if (result) {
      files.value = files.value.map(f => f.id === file.id ? { ...f, status: 'deleting', delete_error: false } : f)
      notice.value = '삭제를 요청했습니다. 파일 제거가 확인되면 사용량이 반환됩니다.'
    } else {
      files.value = files.value.filter(f => f.id !== file.id); clearLocalFile(file.id)
      notice.value = '파일 삭제가 완료됐습니다.'
    }
    const storage = await api.storageUsage()
    if (alive) usage.value = storage
  } catch (e) { report(e) }
  finally { deleting.value = '' }
}
function date(value: string) { return new Intl.DateTimeFormat('ko-KR', { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(value)) }
onMounted(async () => { await load(); if (alive) refreshTimer = setTimeout(poll, 4000) })
onBeforeUnmount(() => { alive = false; controller?.abort(); clearTimeout(refreshTimer) })
</script>

<template>
  <main class="file-workspace">
    <header class="file-heading">
      <div><p class="eyebrow">내 파일</p><h1>파일 보관함</h1><p class="muted">나만 볼 수 있는 파일을 올리고 내려받습니다.</p></div>
      <button class="quiet" :disabled="loading" @click="error = ''; load()">새로고침</button>
    </header>
    <p v-if="error" class="admin-error" role="alert">{{ error }}</p>
    <p v-if="notice" class="save-notice" role="status">{{ notice }}</p>
    <section v-if="usage" class="storage-summary" aria-label="내 저장 공간">
      <div><span>업로드 완료</span><strong>{{ formatBytes(usage.used_bytes) }}</strong></div>
      <div><span>사용·예약 합계</span><strong>{{ formatBytes(usage.reserved_bytes) }}</strong></div>
      <div><span>저장 한도</span><strong>{{ formatLimit(usage.storage_limit_bytes) }}</strong></div>
    </section>
    <p v-if="usage?.storage_limit_bytes === 0" class="storage-help">새 업로드가 중지된 계정입니다. 이미 예약된 업로드는 이어 올릴 수 있습니다.</p>
    <section class="file-uploader" aria-labelledby="upload-title">
      <div><h2 id="upload-title">파일 업로드</h2><p class="muted">한 번에 한 파일 · 파일당 최대 10 GiB</p></div>
      <label class="file-picker">파일 선택<input type="file" :disabled="busy || !!cancellation || !!deleting" @change="choose"></label>
      <template v-if="selected">
        <div class="upload-selected"><strong>{{ selected.name }}</strong><span class="muted">{{ formatBytes(selected.size) }}</span></div>
        <div class="upload-status"><span role="status">{{ stageLabel }}</span><span v-if="busy || stage === 'paused'">{{ percent }}%</span></div>
        <progress v-if="stage !== 'idle'" :value="stage === 'fingerprint' ? checked : transferred" :max="selected.size || 1" :aria-label="stageLabel" />
        <p v-if="stage === 'uploading' || stage === 'paused'" class="muted transfer-count">서버 저장 확인 {{ formatBytes(transferred) }} / {{ formatBytes(selected.size) }}</p>
        <div class="upload-actions">
          <button v-if="busy" class="quiet" @click="pause">일시정지</button>
          <button v-else-if="!['verifying', 'ready'].includes(stage)" :disabled="!!cancellation" @click="upload">{{ stage === 'idle' ? '업로드 시작' : '다시 시도·이어 올리기' }}</button>
          <span v-if="stage === 'verifying'" class="muted">서버 검증이 끝나면 다운로드할 수 있습니다.</span>
        </div>
      </template>
      <p class="storage-help">다른 화면으로 이동하거나 창을 닫으면 전송이 멈춥니다. 이 브라우저에서 같은 파일을 다시 선택하면 저장된 위치부터 이어 올립니다. 파일 내용은 브라우저에 보관하지 않습니다.</p>
      <p v-if="localRecords.length" class="resume-notice">이 브라우저에 미완료 업로드 {{ localRecords.length }}개의 재개 정보가 있습니다. 같은 파일을 선택하고 업로드를 시작하세요.</p>
    </section>
    <section class="file-list" aria-labelledby="files-title">
      <p class="storage-help">삭제 중인 파일도 제거가 확인될 때까지 사용량에 포함됩니다. 삭제가 지연되면 자동 재시도하며, 직접 다시 요청할 수도 있습니다.</p>
      <header><h2 id="files-title">내 파일 목록</h2><span v-if="usage" class="muted">파일·예약 {{ usage.file_count }}개</span></header>
      <p v-if="loading && !files.length" role="status">파일을 불러오는 중입니다.</p>
      <div v-else-if="!files.length" class="files-empty"><h3>아직 파일이 없습니다</h3><p>첫 파일을 선택해 업로드해 보세요.</p></div>
      <ul v-else class="file-items">
        <li v-for="file in files" :key="file.id" class="file-item">
          <div class="file-name"><strong>{{ file.original_name }}</strong><span>{{ formatBytes(file.size_bytes) }} · {{ date(file.created_at) }}</span></div>
          <span class="file-state" :class="{ 'file-ready': file.status === 'ready', 'file-failed': file.status === 'failed' }">{{ file.delete_error && file.status === 'deleting' ? '삭제 지연·자동 재시도 예정' : states[file.status] ?? file.status }}</span>
          <div class="file-actions">
            <a v-if="file.status === 'ready'" class="button download-button" :href="`/api/files/${file.id}/content`" download>다운로드</a>
            <button v-if="['pending', 'uploading', 'verifying'].includes(file.status)" class="quiet" :disabled="busy || !!cancellation || !!deleting" @click="cancel(file)">{{ cancellation === file.id ? '취소 중…' : '업로드 취소' }}</button>
            <button v-if="['ready', 'failed', 'deleting'].includes(file.status)" class="quiet danger" :disabled="busy || !!cancellation || !!deleting || (file.status === 'deleting' && !file.delete_error)" @click="deleteFile(file)">{{ deleting === file.id ? '요청 중…' : file.status === 'deleting' ? file.delete_error ? '삭제 재시도' : '삭제 중…' : '삭제' }}</button>
          </div>
        </li>
      </ul>
      <button v-if="cursor" class="quiet load-more" :disabled="loading" @click="load(true)">{{ loading ? '불러오는 중…' : '더 보기' }}</button>
    </section>
  </main>
</template>
