import { getCurrentWindow, LogicalPosition, LogicalSize } from '@tauri-apps/api/window'

import type { WindowState } from '../api'

export async function fitWindowToScreen() {
  const win = getCurrentWindow()
  const availW = window.screen.availWidth
  const availH = window.screen.availHeight
  const small = availW < 1280
  const width = small ? Math.round(availW * 0.88) : Math.min(1040, Math.round(availW * 0.7))
  const height = small ? Math.round(availH * 0.88) : Math.min(680, Math.round(availH * 0.76))
  await win.setSize(new LogicalSize(Math.max(900, width), Math.max(560, height)))
  await win.center()
  await win.show()
}

export async function restoreOrFit(saved: WindowState | null) {
  const win = getCurrentWindow()
  if (!saved) {
    await fitWindowToScreen()
    return
  }
  const aw = window.screen.availWidth
  const ah = window.screen.availHeight
  const width = Math.max(900, Math.min(saved.w, Math.round(aw * 0.95)))
  const height = Math.max(560, Math.min(saved.h, Math.round(ah * 0.95)))

  await win.setSize(new LogicalSize(width, height))
  if (saved.maximized) {
    await win.maximize()
  } else {
    const outside = saved.x < 0 || saved.y < 0 || saved.x + width > aw || saved.y + height > ah
    if (outside) await win.center()
    else await win.setPosition(new LogicalPosition(saved.x, saved.y))
  }
  await win.show()
}
