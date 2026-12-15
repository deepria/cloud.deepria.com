export const GIB = 1024 ** 3

export function parseStorageLimit(value: string | number, unlimited: boolean): number | null {
  if (unlimited) return null
  if (typeof value === 'string' && !value.trim()) throw new Error('저장 한도를 입력해 주세요.')
  const gib = Number(value)
  const bytes = Math.round(gib * GIB)
  if (!Number.isFinite(gib) || gib < 0 || !Number.isSafeInteger(bytes) || (gib > 0 && bytes === 0)) {
    throw new Error('저장 한도는 0 이상의 유효한 용량이어야 합니다.')
  }
  return bytes
}

export function formatBytes(bytes: number): string {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  return `${new Intl.NumberFormat('ko-KR', { maximumFractionDigits: 2 }).format(value)} ${units[unit]}`
}

export function formatLimit(bytes: number | null): string {
  return bytes === null ? '무제한' : bytes === 0 ? '새 업로드 중지' : formatBytes(bytes)
}
