// Visão de armazenamento/dispositivos (Partes 7 e 15): lógica pura, sem rede.
import type { DeviceView, StorageContributionView, StorageGuardView } from './models'

export const CONTRIBUTION_MIN_GB = 1
export const CONTRIBUTION_MAX_GB = 10
/** Sem valor no KV o core entrega 1 GiB; a UI nunca começa "não configurada". */
export const CONTRIBUTION_DEFAULT_GB = 1

/** Arredonda para o passo de 0,5 GB e mantém dentro dos limites do core. */
export function clampContributionGb(gb: number): number {
  if (!Number.isFinite(gb)) return CONTRIBUTION_MIN_GB
  const passo = Math.round(gb * 2) / 2
  return Math.min(CONTRIBUTION_MAX_GB, Math.max(CONTRIBUTION_MIN_GB, passo))
}

/** GB efetivo: o valor do backend ou o padrão de 1 GB quando ele não veio. */
export function effectiveContributionGb(c: StorageContributionView | null): number {
  if (!c || !Number.isFinite(c.gb) || c.gb <= 0) return CONTRIBUTION_DEFAULT_GB
  return clampContributionGb(c.gb)
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const unidades = ['B', 'KB', 'MB', 'GB', 'TB']
  let valor = bytes
  let i = 0
  while (valor >= 1024 && i < unidades.length - 1) {
    valor /= 1024
    i += 1
  }
  const casas = i === 0 ? 0 : valor >= 100 ? 0 : valor >= 10 ? 1 : 2
  return `${valor.toFixed(casas).replace('.', ',')} ${unidades[i]}`
}

export function contributionLabel(c: StorageContributionView | null): string {
  const gb = effectiveContributionGb(c)
  const bytes = c && c.bytes > 0 ? c.bytes : gb * (1 << 30)
  const base = `${formatBytes(bytes)} (${gb.toFixed(1).replace('.', ',')} GB)`
  return c?.configured ? base : `${base} (padrão)`
}

/** 0–100; -1 (sem orçamento) vira null para a UI não inventar barra. */
export function utilizationPercent(g: StorageGuardView | null): number | null {
  if (!g || !Number.isFinite(g.utilization) || g.utilization < 0) return null
  return Math.min(100, Math.round(g.utilization * 100))
}

export function guardPressure(g: StorageGuardView | null): 'ok' | 'atencao' | 'cheio' | 'desconhecido' {
  const pct = utilizationPercent(g)
  if (pct === null) return 'desconhecido'
  if (pct >= 95) return 'cheio'
  if (pct >= 75) return 'atencao'
  return 'ok'
}

export function deviceStateLabel(d: DeviceView, now = Date.now()): string {
  if (d.revoked_at) return 'revogado'
  const idade = now - (d.last_seen || 0)
  if (idade <= 5 * 60_000) return 'ativo agora'
  if (idade <= 24 * 60 * 60_000) return 'visto hoje'
  if (idade <= 7 * 24 * 60 * 60_000) return 'visto nesta semana'
  return 'inativo'
}

export function shortDeviceId(id: string): string {
  const t = (id ?? '').trim()
  if (t.length <= 12) return t
  return `${t.slice(0, 6)}…${t.slice(-4)}`
}

export function sortDevices(devices: DeviceView[], selfId?: string | null): DeviceView[] {
  return [...devices].sort((a, b) => {
    if (a.device_id === selfId) return -1
    if (b.device_id === selfId) return 1
    if (Boolean(a.revoked_at) !== Boolean(b.revoked_at)) return a.revoked_at ? 1 : -1
    return (b.last_seen || 0) - (a.last_seen || 0)
  })
}
