import { ApiError, type CloudFile } from './api'

// A tombstoned owned file returns 404. Other failures must preserve the row and
// its charge in the UI; authentication/transport failures are not completion.
export async function refreshFileRows(rows: CloudFile[], read: (id: string) => Promise<CloudFile>) {
  const refreshed = await Promise.all(rows.map(async row => {
    try { return await read(row.id) }
    catch (error) {
      if (error instanceof ApiError && error.status === 404) return null
      throw error
    }
  }))
  return refreshed.filter((row): row is CloudFile => row !== null)
}
