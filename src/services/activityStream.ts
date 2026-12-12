// Activity Stream (DI Etapa 5): histórico do servidor para dono/moderação.
// Lógica pura de paginação por cursor (created_at, id); permissão é do backend.
import type { AuditEntry } from './models'

export const ACTIVITY_PAGE_LIMIT = 50

export interface AuditCursor {
  createdAt: number
  id: string
}

export type ActivityStreamStatus =
  | 'idle' // sem comunidade selecionada: nada é carregado
  | 'loading' // primeira página em voo
  | 'loadingMore' // página seguinte em voo
  | 'ready'
  | 'error' // falha de rede/protocolo; itens já carregados são preservados
  | 'denied' // backend recusou por permissão; distinto de erro de rede

export interface ActivityStreamState {
  communityId: string | null
  items: AuditEntry[]
  cursor: AuditCursor | null
  hasMore: boolean
  status: ActivityStreamStatus
  error: string | null
}

export function initialActivityState(): ActivityStreamState {
  return { communityId: null, items: [], cursor: null, hasMore: false, status: 'idle', error: null }
}

// Espelha a mensagem do core ("sem permissão para ver o histórico").
const PERMISSION_MARKERS = ['sem permissão', 'não autorizado', 'forbidden', 'unauthorized']

export function isActivityPermissionError(message: string): boolean {
  const low = (message ?? '').toLowerCase()
  return PERMISSION_MARKERS.some((m) => low.includes(m))
}

/** Troca de comunidade reinicia tudo; mesma comunidade não recarrega sozinha. */
export function selectActivityCommunity(state: ActivityStreamState, communityId: string | null): ActivityStreamState {
  if (state.communityId === communityId) return state
  if (!communityId) return initialActivityState()
  return { ...initialActivityState(), communityId }
}

/** Próxima requisição a partir do estado; null significa "nada a fazer". */
export function nextActivityRequest(state: ActivityStreamState): { communityId: string; cursor: AuditCursor | null } | null {
  if (!state.communityId) return null
  if (state.status === 'loading' || state.status === 'loadingMore') return null
  if (state.status === 'denied') return null
  if (state.items.length > 0 && !state.hasMore) return null
  if (state.items.length > 0 && !state.cursor) return null
  return { communityId: state.communityId, cursor: state.items.length ? state.cursor : null }
}

/** Aceita a requisição de nextActivityRequest; null repete o "nada a fazer". */
export function beginActivityRequest(state: ActivityStreamState): ActivityStreamState | null {
  if (!nextActivityRequest(state)) return null
  return { ...state, status: state.items.length === 0 ? 'loading' : 'loadingMore', error: null }
}

/** Dedupe por id; cursor avança pelo último item cru da página, mesmo se repetido. */
export function applyActivityPage(state: ActivityStreamState, page: AuditEntry[], limit: number = ACTIVITY_PAGE_LIMIT): ActivityStreamState {
  const vistos = new Set(state.items.map((e) => e.id))
  const novos: AuditEntry[] = []
  for (const e of page) {
    if (vistos.has(e.id)) continue
    vistos.add(e.id)
    novos.push(e)
  }
  const ultimo = page.length ? page[page.length - 1] : null
  return {
    ...state,
    items: [...state.items, ...novos],
    cursor: ultimo ? { createdAt: ultimo.created_at, id: ultimo.id } : state.cursor,
    hasMore: page.length >= limit,
    status: 'ready',
    error: null,
  }
}

/** Erro preserva o que já foi carregado; permissão negada é estado próprio. */
export function failActivityLoad(state: ActivityStreamState, message: string): ActivityStreamState {
  if (isActivityPermissionError(message)) return { ...state, status: 'denied', error: message }
  return { ...state, status: 'error', error: message }
}

const ACTION_LABELS: Record<string, string> = {
  ban: 'baniu',
  unban: 'desbaniu',
  kick: 'expulsou',
  mute: 'silenciou',
  unmute: 'removeu o silêncio de',
  warn: 'registrou aviso para',
  rules: 'atualizou as regras do servidor',
  lock: 'trancou o canal',
  unlock: 'destrancou o canal',
  pin: 'fixou uma mensagem',
  audit: 'consultou a auditoria',
}

export function auditActionLabel(action: string): string {
  return ACTION_LABELS[action] ?? action
}

/** Identificador curto para exibir: nunca o fingerprint completo. */
export function shortFingerprint(fp: string): string {
  const t = (fp ?? '').trim()
  if (!t) return ''
  return t.length <= 8 ? t : `${t.slice(0, 8)}…`
}

export function describeAuditEntry(entry: AuditEntry): string {
  const quem = shortFingerprint(entry.actor_fp) || 'alguém'
  const acao = auditActionLabel(entry.action)
  const alvo = entry.target_fp ? ` ${shortFingerprint(entry.target_fp)}` : ''
  return `${quem} ${acao}${alvo}`.trim()
}

export function formatActivityTime(ts: number): string {
  return new Date(ts).toLocaleString('pt-BR')
}

/** Categorias do filtro (Parte 14); cada uma é uma lista de ações exatas. */
export type ActivityCategory = 'moderacao' | 'membros' | 'canais' | 'servidor'

export const ACTIVITY_CATEGORY_ACTIONS: Record<ActivityCategory, string[]> = {
  moderacao: ['ban', 'unban', 'kick', 'mute', 'unmute', 'warn'],
  membros: ['member_join', 'member_leave', 'role', 'roles', 'permission', 'permissions'],
  canais: ['channel', 'channel_create', 'channel_delete', 'lock', 'unlock', 'pin'],
  servidor: ['rules', 'settings', 'audit', 'apps_install'],
}

const ACTION_TO_CATEGORY: Record<string, ActivityCategory> = Object.fromEntries(
  Object.entries(ACTIVITY_CATEGORY_ACTIONS).flatMap(([cat, actions]) =>
    actions.map((a) => [a, cat as ActivityCategory]),
  ),
)

export function activityCategory(action: string): ActivityCategory | 'outros' {
  return ACTION_TO_CATEGORY[(action ?? '').trim().toLowerCase()] ?? 'outros'
}

export interface ActivityFilters {
  query: string
  fromMs: number
  toMs: number
  category: ActivityCategory | ''
}

export const EMPTY_ACTIVITY_FILTERS: ActivityFilters = {
  query: '',
  fromMs: 0,
  toMs: 0,
  category: '',
}

export function hasActivityFilters(f: ActivityFilters): boolean {
  return Boolean(f.query.trim() || f.fromMs || f.toMs || f.category)
}

/** Filtro local para itens já carregados; o backend aplica o mesmo critério. */
export function filterActivityEntries(items: AuditEntry[], f: ActivityFilters): AuditEntry[] {
  const q = f.query.trim().toLowerCase()
  const acoes = f.category ? new Set(ACTIVITY_CATEGORY_ACTIONS[f.category]) : null
  return items.filter((e) => {
    if (f.fromMs && e.created_at < f.fromMs) return false
    if (f.toMs && e.created_at > f.toMs) return false
    if (acoes && !acoes.has(e.action.trim().toLowerCase())) return false
    if (q && !`${e.actor_fp} ${e.target_fp} ${e.reason} ${e.action}`.toLowerCase().includes(q)) return false
    return true
  })
}

/** Parâmetros do comando `audit_list`; listas vazias viram null. */
export function activityFilterParams(f: ActivityFilters): {
  query: string | null
  fromMs: number | null
  toMs: number | null
  action: string | null
} {
  const q = f.query.trim().slice(0, 80)
  const acoes = f.category ? ACTIVITY_CATEGORY_ACTIONS[f.category].join(',') : ''
  return {
    query: q || null,
    fromMs: f.fromMs || null,
    toMs: f.toMs || null,
    action: acoes || null,
  }
}
