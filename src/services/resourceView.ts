// Visão do Adaptive Resource Manager (DI 12): rótulos e linhas puras.
import type { ResourceLoad, ResourcePolicy, ResourceSample } from './models'
import { formatBytes } from './storageView.ts'

export const MAX_OPS_OPTIONS: Array<number | null> = [null, 1, 2, 4, 8]

export function loadLabel(load: ResourceLoad): string {
  return load === 'saturated' ? 'Saturada' : load === 'elevated' ? 'Elevada' : 'Normal'
}

export function loadColor(load: ResourceLoad): string {
  return load === 'saturated' ? '#ff9c9c' : load === 'elevated' ? '#f5d76e' : '#8cf5b8'
}

export function policySummary(policy: ResourcePolicy): string {
  const partes: string[] = []
  if (policy.sync_interval_multiplier > 1) {
    partes.push(`sincronização ${policy.sync_interval_multiplier}× mais espaçada`)
  }
  if (policy.max_transfers < 4) partes.push(`${policy.max_transfers} transferência(s) por vez`)
  if (!policy.discovery_enabled) partes.push('descoberta pausada')
  if (policy.background_paused) partes.push('tarefas de fundo pausadas')
  return partes.length ? partes.join(' · ') : 'Sem redução: recursos em nível normal.'
}

export function formatPercent(value: number | null): string {
  return value === null || !Number.isFinite(value) ? '—' : `${Math.round(value)}%`
}

export function formatRate(value: number | null): string {
  return value === null || !Number.isFinite(value) ? '—' : `${Math.round(value)} kbps`
}

export interface ResourceRow {
  id: string
  label: string
  value: string
}

/** Só mostra o que foi observado; sensor ausente fica "—", nunca zero. */
export function resourceRows(sample: ResourceSample | null): ResourceRow[] {
  if (!sample) return []
  const disco =
    sample.storage_free_bytes === null
      ? '—'
      : sample.storage_total_bytes !== null && sample.storage_total_bytes > 0
        ? `${formatBytes(sample.storage_free_bytes)} livres de ${formatBytes(sample.storage_total_bytes)}`
        : `${formatBytes(sample.storage_free_bytes)} livres`
  return [
    { id: 'cpu', label: 'CPU', value: formatPercent(sample.cpu_pct) },
    { id: 'ram', label: 'RAM', value: formatPercent(sample.ram_pct) },
    {
      id: 'battery',
      label: 'Bateria',
      value:
        sample.battery_pct === null
          ? '—'
          : `${formatPercent(sample.battery_pct)}${sample.battery_charging === true ? ' (carregando)' : sample.battery_charging === false ? ' (na bateria)' : ''}`,
    },
    { id: 'storage', label: 'Disco', value: disco },
    {
      id: 'network',
      label: 'Rede',
      value:
        sample.online === false
          ? 'Offline'
          : `${formatRate(sample.net_kbps)}${sample.concurrent_ops !== null ? ` · ${sample.concurrent_ops} peer(s)` : ''}`,
    },
  ]
}
