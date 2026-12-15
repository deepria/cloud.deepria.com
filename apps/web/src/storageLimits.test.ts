import { expect, test, vi, afterEach } from 'vitest'
import { api } from './api'
import { formatLimit, GIB, parseStorageLimit } from './storageLimits'

afterEach(() => vi.unstubAllGlobals())

test('unlimited is explicit; zero pauses new uploads; fractions convert to bytes', () => {
  expect(parseStorageLimit('', true)).toBeNull()
  expect(parseStorageLimit('0', false)).toBe(0)
  expect(parseStorageLimit('100', false)).toBe(100 * GIB)
  expect(parseStorageLimit('0.5', false)).toBe(GIB / 2)
  expect(parseStorageLimit(80, false)).toBe(80 * GIB)
  expect(parseStorageLimit(0, false)).toBe(0)
  expect(formatLimit(null)).toBe('무제한')
  expect(formatLimit(0)).toBe('새 업로드 중지')
})

test('empty, negative, nonnumeric, infinite and unsafe limits cannot silently change policy', () => {
  for (const input of ['', ' ', '-1', 'not-a-number', 'Infinity', '1e100', '0.00000000001']) {
    expect(() => parseStorageLimit(input, false)).toThrow()
  }
})

test('quota changes include the original version and explicit null and cannot send role fields', async () => {
  const fetchMock = vi.fn(async () => Response.json({ id: 'user' }))
  vi.stubGlobal('fetch', fetchMock)
  await api.setStorageLimit('user/id', null, 7)
  expect(fetchMock).toHaveBeenCalledWith('/api/admin/users/user%2Fid/storage-limit', expect.objectContaining({
    method: 'PATCH', credentials: 'same-origin', cache: 'no-store',
    body: JSON.stringify({ storage_limit_bytes: null, version: 7 }),
  }))
})
