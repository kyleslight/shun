import type { ImageContent } from '@earendil-works/pi-ai'

export type SessionInput = { messageId?: string; text: string; images?: ImageContent[]; mode: 'steer' | 'followUp' }
export type SessionInputControl = { send(input: SessionInput): Promise<void> }

/** A run-scoped handle. The session owns delivery order and tool-loop semantics. */
export class SessionInputHandle {
  private control?: SessionInputControl
  private closed = false
  private ready: Promise<void>
  private resolve!: () => void
  constructor() { this.ready = new Promise(resolve => { this.resolve = resolve }) }
  bind = (control: SessionInputControl) => { if (!this.closed) { this.control = control; this.resolve() } }
  close() { this.closed = true; this.control = undefined; this.resolve() }
  async send(input: SessionInput) {
    await this.ready
    if (this.closed || !this.control) throw Error('This run has ended. Send again to continue the conversation.')
    await this.control.send(input)
  }
}

/** Correlates accepted input with native user-message events, including repeated text. */
export class SessionInputReceipts {
  private pending: SessionInput[] = []
  private report: (messageId: string, state: 'consumed' | 'not-consumed') => void
  constructor(report: (messageId: string, state: 'consumed' | 'not-consumed') => void) { this.report = report }
  add(input: SessionInput) { if (input.messageId) this.pending.push(input) }
  remove(input: SessionInput) { this.pending = this.pending.filter(item => item !== input) }
  observe(message: { role: string; content?: unknown }) {
    if (message.role !== 'user') return
    const text = typeof message.content === 'string' ? message.content : Array.isArray(message.content) ? message.content.filter(b => b.type === 'text').map(b => b.text).join('\n') : ''
    const index = this.pending.findIndex(input => input.text === text)
    if (index < 0) return
    const [input] = this.pending.splice(index, 1)
    this.report(input.messageId!, 'consumed')
  }
  close() { for (const input of this.pending.splice(0)) this.report(input.messageId!, 'not-consumed') }
}
