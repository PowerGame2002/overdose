// Dev-only Vite config: serves the real launcher (launcher/index.html,
// launcher/src) in a plain browser with the Tauri APIs replaced by mocks.
// Not used by `pnpm build`. Run:
//   node_modules/.bin/vite --config preview/vite.preview.config.ts
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'

const mock = (file: string) => fileURLToPath(new URL(`./mocks/${file}`, import.meta.url))

export default defineConfig({
  root: fileURLToPath(new URL('..', import.meta.url)),
  clearScreen: false,
  resolve: {
    alias: [
      { find: /^@tauri-apps\/api\/core$/, replacement: mock('tauri-core.ts') },
      { find: /^@tauri-apps\/api\/event$/, replacement: mock('tauri-event.ts') },
      { find: /^@tauri-apps\/api\/window$/, replacement: mock('tauri-window.ts') },
      { find: /^@tauri-apps\/api\/webview$/, replacement: mock('tauri-webview.ts') },
      { find: /^@tauri-apps\/plugin-dialog$/, replacement: mock('plugin-dialog.ts') },
    ],
  },
  optimizeDeps: { exclude: ['@tauri-apps/api', '@tauri-apps/plugin-dialog'] },
  server: { host: '127.0.0.1', port: 1430, strictPort: true },
})
