import type { DownloadStatus } from './downloadQueue.ts'
import { LARGE_DOWNLOAD_BYTES, type DownloadDirPromptInfo } from './downloadDirPrompt.ts'

export type DownloadActionKind =
  | 'no-announce'
  | 'resaved'
  | 'resumed'
  | 'retried'
  | 'enqueued'

export function decideDownloadAction(
  complete: boolean,
  status: DownloadStatus | undefined,
): DownloadActionKind {
  if (status === 'paused') return 'resumed'
  if (status === 'failed') return 'retried'
  if (status === 'completed') return 'resaved'
  if (complete) return 'enqueued'
  return 'enqueued'
}

export function canDownload(announced: boolean): boolean {
  return announced
}

export interface LargeDestinationDeps {
  getDir: () => Promise<string>
  getFreeBytes: (dir: string) => Promise<number>
  chooseDir: (info: DownloadDirPromptInfo) => Promise<string | null>
  setDir: (dir: string) => Promise<void>
}

export async function confirmLargeDestination(
  meta: { name: string; size: number },
  native: boolean,
  deps: LargeDestinationDeps,
): Promise<boolean> {
  if (!native || !Number.isFinite(meta.size) || meta.size < LARGE_DOWNLOAD_BYTES) return true
  try {
    const dir = await deps.getDir()
    let freeBytes = 0
    try { freeBytes = await deps.getFreeBytes(dir) } catch { freeBytes = 0 }
    const chosen = await deps.chooseDir({ name: meta.name, size: meta.size, dir, freeBytes })
    if (chosen === null) return false
    if (chosen !== dir) await deps.setDir(chosen)
    return true
  } catch {
    return false
  }
}
