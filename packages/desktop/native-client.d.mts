export type NativeCall = (method: string, input?: Record<string, unknown>) => Promise<unknown>
export function nativeClient(signal?: AbortSignal): NativeCall
