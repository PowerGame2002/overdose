// Preview stand-in for @tauri-apps/api/webview. setZoom rejects so the
// launcher takes its browser fallback (CSS zoom), as in `vite dev`.
const view = {
  label: 'main',
  async setZoom(_zoom: number) { throw new Error('preview: no webview zoom') },
}

export function getCurrentWebview() { return view }
