// Preview stand-in for @tauri-apps/api/event. Handlers are kept so the
// preview can replay fake backend events (see fixtures.ts `emitStartupEvents`).
type Handler<T> = (event: { event: string; id: number; payload: T }) => void
export type UnlistenFn = () => void

const handlers = new Map<string, Set<Handler<unknown>>>()
let nextId = 1

export async function listen<T>(event: string, handler: Handler<T>): Promise<UnlistenFn> {
  let set = handlers.get(event)
  if (!set) handlers.set(event, (set = new Set()))
  set.add(handler as Handler<unknown>)
  return () => { set!.delete(handler as Handler<unknown>) }
}

export async function once<T>(event: string, handler: Handler<T>): Promise<UnlistenFn> {
  const unlisten = await listen<T>(event, e => { unlisten(); handler(e) })
  return unlisten
}

export async function emit(event: string, payload?: unknown): Promise<void> {
  for (const handler of handlers.get(event) ?? []) handler({ event, id: nextId++, payload })
}
