// Alimenta o Adaptive Resource Manager (DI 12) mesmo com a tela de
// configurações fechada. Só o app nativo observa CPU/RAM/disco reais.
import { services } from './index'
import { downloadManager } from './downloadManager'
import type { ResourcePolicy } from './models'

type BatteryLike = { level: number; charging: boolean }

let timer: ReturnType<typeof setInterval> | null = null
let probing = false

async function webViewBattery(): Promise<{
  batteryPct: number | null
  batteryCharging: boolean | null
}> {
  const nav = navigator as Navigator & { getBattery?: () => Promise<BatteryLike> }
  if (!nav.getBattery) return { batteryPct: null, batteryCharging: null }
  try {
    const b = await nav.getBattery()
    return {
      batteryPct: Number.isFinite(b.level) ? b.level * 100 : null,
      batteryCharging: typeof b.charging === 'boolean' ? b.charging : null,
    }
  } catch {
    return { batteryPct: null, batteryCharging: null }
  }
}

/** Aplica a política vigente às tarefas que o app controla. */
export function applyResourcePolicy(policy: ResourcePolicy): void {
  downloadManager.setMaxTransfers(policy.max_transfers)
}

async function tick(): Promise<void> {
  if (!services.resourceProbe || probing) return
  probing = true
  try {
    const bat = await webViewBattery()
    const status = await services.resourceProbe({
      online: typeof navigator.onLine === 'boolean' ? navigator.onLine : null,
      ...bat,
    })
    applyResourcePolicy(status.policy)
  } catch {
    // Sem sensor não há decisão a tomar; o download segue no teto anterior.
  } finally {
    probing = false
  }
}

export function startResourceMonitor(): void {
  if (timer || !services.resourceProbe) return
  void tick()
  timer = setInterval(() => { void tick() }, 20_000)
}

export function stopResourceMonitor(): void {
  if (timer) clearInterval(timer)
  timer = null
}
