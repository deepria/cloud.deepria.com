<script setup lang="ts">
import IconButton from "./IconButton.vue";
import { computed, onMounted, reactive, ref } from 'vue'
import { api, ApiError, type ManagedUser, type StorageLimitChange, type User } from './api'
import { useUpdateBlocker } from './pwa'
import { formatBytes, formatLimit, GIB, parseStorageLimit } from './storageLimits'

const props = defineProps<{ user: User }>()
const emit = defineEmits<{ 'session-expired': [] }>()
const expanded = reactive<Record<string,boolean>>({})
const users = ref<ManagedUser[]>([])
const changes = ref<StorageLimitChange[]>([])
const loading = ref(false)
const error = ref('')
const edits = reactive<Record<string, { unlimited: boolean; amount: string | number }>>({})
const saving = reactive<Record<string, boolean>>({})
const messages = reactive<Record<string, string>>({})
const errors = reactive<Record<string, string>>({})
useUpdateBlocker('저장 한도 편집',computed(()=>Object.values(saving).some(Boolean)||users.value.some(isChanged)))
const totalUsed = computed(() => users.value.reduce((sum, user) => sum + user.used_bytes, 0))
const totalReserved = computed(() => users.value.reduce((sum, user) => sum + user.reserved_bytes, 0))

function setEdit(user: ManagedUser) {
  edits[user.id] = {
    unlimited: user.storage_limit_bytes === null,
    amount: user.storage_limit_bytes === null ? '' : String(user.storage_limit_bytes / GIB),
  }
}

async function load() {
  if (!props.user.is_admin || loading.value) return
  loading.value = true
  error.value = ''
  try {
    const [accounts, history] = await Promise.all([api.adminUsers(), api.storageLimitChanges()])
    accounts.items.forEach(setEdit)
    users.value = accounts.items
    changes.value = history.items
    for (const id of Object.keys(messages)) delete messages[id]
    for (const id of Object.keys(errors)) delete errors[id]
  } catch (e) {
    error.value = e instanceof Error ? e.message : '관리 정보를 불러오지 못했습니다.'
    if (e instanceof ApiError && (e.status === 401 || e.status === 403)) {
      users.value = []
      changes.value = []
      emit('session-expired')
    }
  } finally {
    loading.value = false
  }
}

function clearMessage(id: string) {
  delete messages[id]
  delete errors[id]
}

function isChanged(user: ManagedUser): boolean {
  try {
    const edit = edits[user.id]
    return parseStorageLimit(edit.amount, edit.unlimited) !== user.storage_limit_bytes
  } catch {
    return true
  }
}

async function save(user: ManagedUser) {
  clearMessage(user.id)
  try {
    const edit = edits[user.id]
    const limit = parseStorageLimit(edit.amount, edit.unlimited)
    saving[user.id] = true
    const updated = await api.setStorageLimit(user.id, limit, user.storage_limit_version)
    users.value = users.value.map(item => item.id === updated.id ? updated : item)
    setEdit(updated)
    messages[user.id] = '저장 한도를 변경했습니다.'
    try {
      changes.value = (await api.storageLimitChanges()).items
    } catch {
      error.value = '한도는 저장됐지만 변경 내역을 불러오지 못했습니다. 새로고침해 주세요.'
    }
  } catch (e) {
    errors[user.id] = e instanceof Error ? e.message : '저장하지 못했습니다.'
    if (e instanceof ApiError && (e.status === 401 || e.status === 403)) emit('session-expired')
  } finally {
    saving[user.id] = false
  }
}

function overLimit(user: ManagedUser) {
  return user.storage_limit_bytes !== null && user.reserved_bytes > user.storage_limit_bytes
}

function dateTime(value: string) {
  return new Intl.DateTimeFormat('ko-KR', { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(value))
}

onMounted(load)
</script>

<template>
  <main class="admin-workspace" aria-label="관리">
    <template v-if="user.is_admin">
<header class="admin-heading">
<IconButton name="refresh" :label="loading?'불러오는 중…':'새로고침'" :disabled="loading || Object.values(saving).some(Boolean)" @click="load" />
</header>
      <p v-if="error" class="admin-error" role="alert">{{ error }}</p>
      <p v-if="loading && !users.length" role="status">관리 정보를 불러오는 중입니다.</p>
      <template v-if="users.length">
        <section class="storage-summary" aria-label="전체 사용 현황">
          <div><span>사용자</span><strong>{{ users.length }}명</strong></div>
          <div><span>업로드 완료</span><strong>{{ formatBytes(totalUsed) }}</strong></div>
          <div><span>사용·예약 합계</span><strong>{{ formatBytes(totalReserved) }}</strong></div>
        </section>
        <p class="storage-help">대기·진행 중인 업로드와 보관 중인 실패 파일도 용량에 포함됩니다. 한도를 낮춰도 기존 파일은 삭제되지 않습니다.</p>
        <section class="managed-users" aria-label="사용자별 저장 한도">
          <article v-for="item in users" :key="item.id" class="managed-user">
<header class="managed-user-heading">
<span class="avatar" aria-hidden="true">{{ Array.from(item.display_name)[0] }}</span>
              <div>
                <h2>{{ item.display_name }}</h2>
                <p class="user-badges"><span v-if="item.is_admin" class="role-badge">관리자</span><span class="muted">{{ item.active ? '활성 계정' : '비활성 계정' }}</span></p>
              </div>
              <span v-if="item.storage_limit_bytes === 0" class="limit-badge">업로드 중지</span>
              <span v-else-if="overLimit(item)" class="limit-badge">한도 초과</span>
<progress v-if="item.storage_limit_bytes" :value="item.reserved_bytes" :max="item.storage_limit_bytes" :aria-label="item.display_name+' 사용·예약 비율'"/>
<span class="usage" title="사용·예약 합계 / 현재 한도">{{formatBytes(item.reserved_bytes)}} / {{formatLimit(item.storage_limit_bytes)}}</span>
<IconButton :label="item.display_name+(expanded[item.id]?' 한도 편집 접기':' 한도 수정')" :name="expanded[item.id]?'close':'edit'" :aria-expanded="!!expanded[item.id]" @click="expanded[item.id]=!expanded[item.id]"/>
</header>
<div v-show="expanded[item.id]">
<dl class="user-storage-stats">
              <div><dt>업로드 완료</dt><dd>{{ formatBytes(item.used_bytes) }}</dd></div>
              <div><dt>사용·예약 합계</dt><dd>{{ formatBytes(item.reserved_bytes) }}</dd></div>
              <div><dt>파일·예약</dt><dd>{{ item.file_count }}개</dd></div>
              <div><dt>현재 한도</dt><dd>{{ formatLimit(item.storage_limit_bytes) }}</dd></div>
            </dl>
            <form class="storage-limit-form" @submit.prevent="save(item)">
              <label class="unlimited-option">
                <input v-model="edits[item.id].unlimited" type="checkbox" :disabled="loading || saving[item.id]" @change="clearMessage(item.id)">
                총 저장 용량 무제한
              </label>
              <div class="storage-limit-input">
                <label :for="`limit-${item.id}`">저장 한도 <span class="muted">(GiB)</span></label>
                <input :id="`limit-${item.id}`" v-model="edits[item.id].amount" type="number" min="0" step="any" inputmode="decimal"
                  :required="!edits[item.id].unlimited" :disabled="edits[item.id].unlimited || loading || saving[item.id]"
                  :aria-describedby="`hint-${item.id}`" @input="clearMessage(item.id)">
                <p :id="`hint-${item.id}`" class="muted">0은 새 업로드를 막습니다. 이미 접수된 업로드는 계속할 수 있으며, 파일당 최대 크기는 10GiB입니다.</p>
              </div>
<IconButton primary type="submit" name="save" :label="saving[item.id]?'저장 중…':'한도 저장'" :disabled="loading || saving[item.id] || !isChanged(item)" />
</form></div>
<p v-if="!expanded[item.id] && isChanged(item)" class="muted">저장하지 않은 한도 변경이 있습니다.</p>
              <p v-if="messages[item.id]" class="save-notice" role="status">{{ messages[item.id] }}</p>
              <p v-if="errors[item.id]" class="admin-error" role="alert">{{ errors[item.id] }}</p>
          </article>
        </section>
      </template>
      <p v-else-if="!loading && !error" class="muted">등록된 사용자가 없습니다.</p>
      <section class="storage-history" aria-labelledby="history-title">
        <header><h2 id="history-title">최근 한도 변경</h2><span class="muted">최근 50건</span></header>
        <div v-if="changes.length" class="history-table-wrap">
          <table>
            <thead><tr><th scope="col">사용자</th><th scope="col">변경 전 → 후</th><th scope="col">변경 관리자</th><th scope="col">시각</th></tr></thead>
            <tbody><tr v-for="change in changes" :key="change.id">
              <td>{{ change.user_name }}</td><td>{{ formatLimit(change.previous_limit_bytes) }} → {{ formatLimit(change.new_limit_bytes) }}</td>
              <td>{{ change.actor_name }}</td><td><time :datetime="change.changed_at">{{ dateTime(change.changed_at) }}</time></td>
            </tr></tbody>
          </table>
        </div>
        <p v-else class="muted">아직 변경 내역이 없습니다.</p>
      </section>
    </template>
    <template v-else><h1>관리자 권한이 필요합니다.</h1><p><RouterLink to="/memos">메모로 돌아가기</RouterLink></p></template>
  </main>
</template>
