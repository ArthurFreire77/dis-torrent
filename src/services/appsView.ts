// Visão de apps P2P (Parte 16): lógica pura de exibição, sem executar nada.
import type { AppLimitsView, AppPermissionView, InstalledAppView } from './models'
import { formatBytes } from './storageView.ts'

export function publisherShort(fp: string): string {
  return fp.length > 8 ? `${fp.slice(0, 8)}…` : fp
}

/** Resumo legível dos limites declarados; o host aplica, a UI só informa. */
export function appBudgetSummary(limits: AppLimitsView): string {
  const seg = Math.max(1, Math.round(limits.cpu_ms_per_min / 1000))
  return `${formatBytes(limits.storage_bytes)} de armazenamento · ${formatBytes(
    limits.net_daily_bytes,
  )}/dia de rede · ${seg} s/min de CPU · ${formatBytes(limits.memory_bytes)} de memória`
}

export function permissionDescription(name: string, catalog: AppPermissionView[]): string {
  return catalog.find((p) => p.name === name)?.description ?? 'permissão desconhecida'
}

export function permissionLabel(name: string, catalog: AppPermissionView[]): string {
  return `${name} — ${permissionDescription(name, catalog)}`
}

/** Concessões sempre dentro do declarado (o backend também recusa escalada). */
export function sanitizeGrants(declared: string[], granted: string[]): string[] {
  const ok = new Set(declared)
  return [...new Set(granted)].filter((p) => ok.has(p))
}

export function appIsGranted(app: InstalledAppView, permission: string): boolean {
  return app.granted.includes(permission)
}

export function appVersionLabel(app: Pick<InstalledAppView, 'name' | 'version'>): string {
  return `${app.name} ${app.version}`
}
