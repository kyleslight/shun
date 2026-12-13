export function hostTaskLink(value: string) {
  try {
    const url = new URL(value)
    if (url.protocol !== 'shun:' || url.hostname !== 'task' || url.search || url.hash) return null
    const id = url.pathname.replace(/^\//, '')
    return !id || /^[a-zA-Z0-9_-]{1,100}$/.test(id) ? { taskId: id } : null
  } catch { return null }
}
