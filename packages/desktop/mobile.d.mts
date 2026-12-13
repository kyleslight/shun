import type { NativeCall } from './native-client.mjs'
import type { RemoteRelayService } from '../../src/main/remote-service.ts'

type Frame = { id?: string; kind: string; payload: Record<string, unknown> }
interface Request {
  (frame: Frame & { kind: 'task.events' }, linkId: string): Promise<{ events: {seq: number}[]; hasMore: boolean }>
  (frame: Frame, linkId: string): Promise<unknown>
}
export function mobileRequests(call: NativeCall): Request
export function mobileTimeline<Input>(call: (method: string, input: Input) => Promise<unknown>, profile: string): {
  request: Request
  sync(host: RemoteRelayService): Promise<() => Promise<void>>
}
