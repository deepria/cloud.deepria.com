import { api, ApiError } from './api'

export const MAX_FILE_BYTES = 10 * 1024 ** 3
export const CHUNK_BYTES = 8 * 1024 ** 2
const VERSION = '1.0.0'
export type SavedUpload = { key: string; fingerprint: string; name: string; size: number; fileId?: string; uploadId?: string; folderId?: string | null }
const storageKey = (owner: string) => `deepria:uploads:v1:${owner}`
const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i

export function savedUploads(owner: string): SavedUpload[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(storageKey(owner)) ?? '[]')
    if (!Array.isArray(value)) return []
    return value.filter((r): r is SavedUpload => r && typeof r === 'object'
      && uuid.test(r.key) && /^[0-9a-f]{64}$/.test(r.fingerprint)
      && typeof r.name === 'string' && Number.isSafeInteger(r.size) && r.size >= 0 && r.size <= MAX_FILE_BYTES
      && (r.fileId === undefined || uuid.test(r.fileId)) && (r.uploadId === undefined || uuid.test(r.uploadId))
      && (r.folderId === undefined || r.folderId === null || uuid.test(r.folderId)))
  } catch { return [] }
}

export function saveUpload(owner: string, record: SavedUpload) {
  const records = savedUploads(owner).filter(r => r.key !== record.key)
  // Preserve all outstanding reservations. Never silently evict a resume key.
  if (records.length >= 100) throw new Error('저장된 업로드가 많습니다. 미완료 업로드를 정리한 뒤 다시 시도해 주세요.')
  try { localStorage.setItem(storageKey(owner), JSON.stringify([...records, record])) }
  catch { throw new Error('이 브라우저에 재개 정보를 저장할 수 없습니다. 저장 공간·개인정보 설정을 확인해 주세요.') }
}
export function forgetUpload(owner: string, key: string) {
  try { localStorage.setItem(storageKey(owner), JSON.stringify(savedUploads(owner).filter(r => r.key !== key))) }
  catch { /* A stale resume record is harmless; the server remains authoritative. */ }
}

// Hash every byte in bounded chunks, chaining the hashes. This is a local identity
// fingerprint, not the server's SHA-256. No file content is saved in browser storage.
export async function fingerprint(file: File, signal: AbortSignal, progress: (bytes: number) => void): Promise<string> {
  let chain = new Uint8Array(32)
  for (let offset = 0; offset < file.size; offset += CHUNK_BYTES) {
    signal.throwIfAborted()
    const data = new Uint8Array(await file.slice(offset, offset + CHUNK_BYTES).arrayBuffer())
    const input = new Uint8Array(chain.length + data.length)
    input.set(chain); input.set(data, chain.length)
    chain = new Uint8Array(await crypto.subtle.digest('SHA-256', input))
    progress(Math.min(offset + CHUNK_BYTES, file.size))
  }
  signal.throwIfAborted()
  return Array.from(chain, b => b.toString(16).padStart(2, '0')).join('')
}

async function tus(path: string, method: string, signal: AbortSignal, headers: Record<string, string> = {}, body?: Blob) {
  const response = await fetch(path, {
    method, headers: { 'Tus-Resumable': VERSION, ...headers }, body,
    credentials: 'same-origin', cache: 'no-store', redirect: 'error',
    signal: AbortSignal.any([signal, AbortSignal.timeout(310_000)]),
  })
  if (!response.ok) {
    let message = `업로드 요청에 실패했습니다. (HTTP ${response.status})`
    try { message = (await response.json()).error?.message ?? message } catch { /* Gateway may return HTML. */ }
    throw new ApiError(response.status, message)
  }
  return response
}

function position(response: Response, size: number) {
  const raw = response.headers.get('Upload-Offset')
  const length = response.headers.get('Upload-Length')
  if (raw === null || !/^\d+$/.test(raw) || (length !== null && Number(length) !== size)) {
    throw new Error('서버 업로드 위치를 확인할 수 없습니다. 다시 시도해 주세요.')
  }
  const offset = Number(raw)
  if (!Number.isSafeInteger(offset) || offset < 0 || offset > size) throw new Error('서버 업로드 위치가 올바르지 않습니다.')
  return offset
}

export async function sendUpload(owner: string, file: File, record: SavedUpload, signal: AbortSignal, progress: (offset: number) => void) {
  signal.throwIfAborted()
  saveUpload(owner, record) // Before the reservation: a lost response can be retried with the same key.
  const reservation = await api.reserveUpload(file, record.key, record.folderId ?? null)
  record.fileId = reservation.file_id; record.uploadId = reservation.upload_id; record.folderId = reservation.folder_id ?? null
  saveUpload(owner, record)
  signal.throwIfAborted()
  if (reservation.status === 'ready') { progress(file.size); return reservation.file_id }
  if (['failed', 'cancelled', 'deleting'].includes(reservation.status)) throw new Error('이 업로드는 이어 올릴 수 없는 상태입니다.')
  const path = `/uploads/${encodeURIComponent(reservation.upload_id)}`
  await tus(path, 'POST', signal, { 'Upload-Length': String(file.size) })
  // HEAD is authoritative after interruptions, including partial PATCH acceptance.
  let offset = position(await tus(path, 'HEAD', signal), file.size)
  progress(offset)
  while (offset < file.size) {
    signal.throwIfAborted()
    const end = Math.min(offset + CHUNK_BYTES, file.size)
    const response = await tus(path, 'PATCH', signal, {
      'Upload-Offset': String(offset), 'Content-Type': 'application/offset+octet-stream',
    }, file.slice(offset, end))
    const accepted = position(response, file.size)
    if (accepted !== end) throw new Error('업로드 응답 위치가 예상과 다릅니다. 다시 시도하면 서버 위치에서 재개합니다.')
    offset = accepted; progress(offset)
  }
  return reservation.file_id
}

export async function cancelUpload(uploadId: string, signal: AbortSignal) {
  await tus(`/uploads/${encodeURIComponent(uploadId)}`, 'DELETE', signal)
}
