/** Observe socket lifecycle without inspecting payloads, credentials, or changing delivery. */
export function diagnosticWebSocket(Base: typeof WebSocket, observe: (event: Record<string, unknown>) => void): typeof WebSocket {
  return class extends Base {
    private readonly diagnosticId = crypto.randomUUID()
    private readonly started = Date.now()
    private received = 0
    private bytes = 0
    private lastEvent = 0
    private report(event: string, fields: Record<string, unknown> = {}) {
      try { observe({ id: this.diagnosticId, transport: 'websocket', event, elapsedMs: Date.now() - this.started, ...fields }) } catch {}
    }
    constructor(...args: ConstructorParameters<typeof WebSocket>) {
      super(...args)
      const url = new URL(String(args[0]))
      this.report('connect', { host: url.hostname, path: url.pathname })
      this.addEventListener('open', () => this.report('open'))
      this.addEventListener('message', event => {
        this.received++
        this.bytes += typeof event.data === 'string' ? Buffer.byteLength(event.data) : event.data?.byteLength || event.data?.size || 0
        this.lastEvent = Date.now()
        if (this.received === 1) this.report('first_event')
      })
      this.addEventListener('error', () => this.report('error', { received: this.received, bytes: this.bytes, idleMs: this.lastEvent ? Date.now() - this.lastEvent : undefined }))
      this.addEventListener('close', event => this.report('close', { code: event.code, clean: event.wasClean, received: this.received, bytes: this.bytes, idleMs: this.lastEvent ? Date.now() - this.lastEvent : undefined }))
    }
    override send(data: Parameters<WebSocket['send']>[0]) {
      this.report('send', { requestBytes: typeof data === 'string' ? Buffer.byteLength(data) : data instanceof Blob ? data.size : data.byteLength })
      return super.send(data)
    }
    override close(...args: Parameters<WebSocket['close']>) {
      this.report('caller_close', { code: args[0] })
      return super.close(...args)
    }
  }
}
