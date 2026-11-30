/** Coalesce text before durable sequence numbers are assigned. */
export class RemoteDeltaBuffer {
  #pending = new Map<string, { taskId: string; runId: string; text: string }>()
  #timers = new Map<string, ReturnType<typeof setTimeout>>()
  private readonly emit: (taskId: string, runId: string, text: string) => void
  private readonly intervalMs: number
  constructor(emit: (taskId: string, runId: string, text: string) => void, intervalMs = 250) {
    this.emit = emit
    this.intervalMs = intervalMs
  }

  push(taskId: string, runId: string, text: string) {
    if (!text) return
    if (text.length > 8192) {
      let offset = 0
      while (offset < text.length) {
        let end = Math.min(offset + 8192, text.length)
        const last = text.charCodeAt(end - 1)
        if (end < text.length && last >= 0xd800 && last <= 0xdbff) end--
        this.push(taskId, runId, text.slice(offset, end))
        offset = end
      }
      return
    }
    const key = `${taskId}\0${runId}`
    if (!this.#timers.has(key)) {
      // First text after a pause is immediate; continuing text is paced.
      this.emit(taskId, runId, text)
      this.#arm(key)
      return
    }
    const pending = this.#pending.get(key)
    if (pending) pending.text += text
    else this.#pending.set(key, { taskId, runId, text })
    // Bound each delta below the remote projection's 64 KB text ceiling.
    if (Buffer.byteLength(this.#pending.get(key)!.text) >= 32 * 1024) this.#drain(key)
  }

  flush(taskId: string, runId: string) {
    const key = `${taskId}\0${runId}`
    const timer = this.#timers.get(key)
    if (timer) clearTimeout(timer)
    this.#timers.delete(key)
    this.#drain(key)
  }

  #arm(key: string) {
    const timer = setTimeout(() => {
      this.#timers.delete(key)
      if (!this.#pending.has(key)) return
      this.#drain(key)
      this.#arm(key)
    }, this.intervalMs)
    timer.unref()
    this.#timers.set(key, timer)
  }

  #drain(key: string) {
    const pending = this.#pending.get(key)
    if (!pending) return
    this.#pending.delete(key)
    this.emit(pending.taskId, pending.runId, pending.text)
  }
}
