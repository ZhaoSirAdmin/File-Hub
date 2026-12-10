import { call } from './client'

export interface Share {
  id: string
  name: string
  path: string
  writable: boolean
  password: string
  enabled: boolean
}

export interface AccessUser {
  id: string
  name: string
  username: string
  /** 只在设置新密码时传明文，服务端会换成哈希后清掉 */
  password: string
  passwordHash: string
  salt: string
  /** 允许访问的共享目录 ID */
  shareIds: string[]
  enabled: boolean
  created: string
}

export interface Access {
  enabled: boolean
  users: AccessUser[]
}

export interface SyncFolder {
  id: string
  name: string
  remoteUrl: string
  shareId: string
  shareName: string
  password: string
  localPath: string
  mode: 'two_way' | 'download_only'
  intervalSecs: number
  enabled: boolean
}

export interface RemoteShare {
  id: string
  name: string
  writable: boolean
  hasPassword: boolean
}

export interface SyncOverview extends SyncFolder {
  status: 'idle' | 'syncing' | 'error' | 'off'
  message: string
  lastSync: string | null
  uploaded: number
  downloaded: number
  deleted: number
  conflicts: number
}

export interface SyncStatus {
  state: string
  message: string
  lastSync: string | null
  uploaded: number
  downloaded: number
  deleted: number
  conflicts: number
}

export interface Settings {
  schemaVersion: number
  port: number
  bindLan: boolean
  autoStart: boolean
  launchAtLogin: boolean
  closeToTray: boolean
  accessLog: boolean
  logRetentionDays: number
  shares: Share[]
  syncs: SyncFolder[]
  access: Access
}

export interface ServiceInfo {
  running: boolean
  port: number
  bindLan: boolean
  urls: string[]
  qr: string | null
}

export interface WindowState {
  x: number
  y: number
  w: number
  h: number
  maximized: boolean
}

export interface AccessEntry {
  time: string
  ip: string
  user: string | null
  share: string
  action: string
  target: string
  size: number | null
  ok: boolean
  note: string | null
}

export interface Stats {
  shares: number
  todayVisits: number
  todayDownloads: number
  todayUploads: number
}

export interface Bootstrap {
  settings: Settings
  service: ServiceInfo
  version: string
  dataDir: string
  appName: string
}

export interface PathInfo {
  exists: boolean
  isDir: boolean
}

export const api = {
  bootstrap: () => call<Bootstrap>('get_bootstrap'),
  saveSettings: (settings: Settings) => call<ServiceInfo>('save_settings', { settings }),
  checkPath: (path: string) => call<PathInfo>('check_path', { path }),
  openPath: (path: string) => call<void>('open_path', { path }),
  openUrl: (url: string) => call<void>('open_url', { url }),
  startService: () => call<ServiceInfo>('start_service'),
  stopService: () => call<ServiceInfo>('stop_service'),
  serviceInfo: () => call<ServiceInfo>('get_service_info'),
  readLogs: (days = 7) => call<AccessEntry[]>('read_access_logs', { days }),
  stats: () => call<Stats>('get_overview_stats'),
  loadWindowState: () => call<WindowState | null>('load_window_state'),
  fetchRemoteShares: (url: string) => call<RemoteShare[]>('fetch_remote_shares', { url }),
  syncOverview: () => call<SyncOverview[]>('get_sync_overview'),
  syncNow: (id: string) => call<SyncStatus>('sync_now', { id }),
  desktopDir: () => call<string>('desktop_dir'),
  ensureDir: (path: string) => call<string>('ensure_dir', { path }),
  logFrontend: (message: string) => call<void>('log_frontend', { message }),
}
