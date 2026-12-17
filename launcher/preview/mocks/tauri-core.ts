// Preview stand-in for @tauri-apps/api/core. `invoke` answers from the
// command table in ../fixtures.ts; unknown commands resolve to null.
import { commands } from '../fixtures'

export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  await new Promise(resolve => setTimeout(resolve, 20))
  const handler = commands[cmd]
  if (!handler) {
    console.warn(`[preview] unmocked invoke: ${cmd}`)
    return null as T
  }
  return structuredClone(await handler(args)) as T
}

export function isTauri(): boolean { return false }
export function convertFileSrc(path: string): string { return path }
