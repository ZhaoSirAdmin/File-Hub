export function fmtSize(size: number | null | undefined): string {
  if (size === null || size === undefined) return '—'
  if (size === 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = size
  let index = 0
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024
    index += 1
  }
  return `${index === 0 || value >= 10 ? Math.round(value) : value.toFixed(1)} ${units[index]}`
}

const ACTION_LABELS: Record<string, string> = {
  login: '登录',
  auth: '验证',
  list: '浏览',
  search: '搜索',
  download: '下载',
  zip: '打包',
  upload: '上传',
  mkdir: '新建',
  rename: '重命名',
  delete: '删除',
}

export function actionLabel(action: string): string {
  return ACTION_LABELS[action] ?? action
}

export function actionGroup(action: string): 'download' | 'upload' | 'manage' {
  if (action === 'download' || action === 'zip') return 'download'
  if (action === 'upload') return 'upload'
  return 'manage'
}

export function baseName(path: string): string {
  const parts = path.replace(/[\\/]+$/, '').split(/[\\/]/)
  return parts[parts.length - 1] ?? ''
}
