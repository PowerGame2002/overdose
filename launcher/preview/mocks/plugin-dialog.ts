// Preview stand-in for @tauri-apps/plugin-dialog: every picker is cancelled.
export async function open(_options?: unknown): Promise<null> {
  console.info('[preview] dialog.open() cancelled')
  return null
}
export async function save(_options?: unknown): Promise<null> { return null }
export async function message(_text: string): Promise<void> {}
export async function ask(_text: string): Promise<boolean> { return false }
export async function confirm(_text: string): Promise<boolean> { return false }
