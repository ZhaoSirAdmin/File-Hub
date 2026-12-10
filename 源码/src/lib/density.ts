export type Density = 'compact' | 'normal' | 'wide'

/**
 * 这个程序整体偏小：逻辑宽 2000 以下统一用紧凑档，
 * 1920×1080 也是 12px 正文 / 28px 控件 / 176px 侧栏。
 */
export function applyDensity(): Density {
  const width = window.screen.availWidth
  const density: Density = width < 2000 ? 'compact' : width > 2560 ? 'wide' : 'normal'
  document.documentElement.dataset.density = density
  return density
}
