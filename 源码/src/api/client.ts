import { invoke } from '@tauri-apps/api/core'

export type AppErr = { code: string; message: string }

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args)
  } catch (e) {
    const err = (typeof e === 'object' && e !== null ? e : {}) as Partial<AppErr>
    throw {
      code: err.code ?? 'OTHER',
      message: err.message ?? '操作失败，请重试',
    } satisfies AppErr
  }
}
