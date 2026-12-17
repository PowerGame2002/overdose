// Preview stand-in for @tauri-apps/api/window.
class PhysicalSize {
  constructor(public width: number, public height: number) {}
}

const win = {
  label: 'main',
  async innerSize() {
    const dpr = window.devicePixelRatio || 1
    return new PhysicalSize(Math.round(window.innerWidth * dpr), Math.round(window.innerHeight * dpr))
  },
  async outerSize() { return this.innerSize() },
  async scaleFactor() { return window.devicePixelRatio || 1 },
  async isMaximized() { return false },
  async isMinimized() { return false },
  async isFullscreen() { return false },
  async minimize() {},
  async maximize() {},
  async unmaximize() {},
  async toggleMaximize() {},
  async close() { console.info('[preview] window.close()') },
  async show() {},
  async hide() {},
  async setFocus() {},
  async setTitle() {},
  async startDragging() {},
  async onResized() { return () => {} },
  async onCloseRequested() { return () => {} },
}

export function getCurrentWindow() { return win }
export { PhysicalSize }
