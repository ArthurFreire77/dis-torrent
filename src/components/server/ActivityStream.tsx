// Activity Stream (DI Etapa 5): histórico do servidor visível a dono/moderação.
// Permissão é do backend; a UI só reflete os estados. Sem polling, sem carga
// automática sem comunidade.
import { useCallback, useEffect, useRef, useState } from 'react'
import { Button, EmptyState, helpStyle, Notice, ui } from '../../shared/ui'
import { services } from '../../services'
import type { AuditEntry } from '../../services/models'
import {
  ACTIVITY_PAGE_LIMIT,
  EMPTY_ACTIVITY_FILTERS,
  applyActivityPage,
  beginActivityRequest,
  describeAuditEntry,
  failActivityLoad,
  filterActivityEntries,
  formatActivityTime,
  hasActivityFilters,
  initialActivityState,
  nextActivityRequest,
  selectActivityCommunity,
  activityFilterParams,
  type ActivityCategory,
  type ActivityFilters,
  type ActivityStreamState,
  type AuditCursor,
} from '../../services/activityStream'

type ActivityFetcher = (
  communityId: string,
  limit: number,
  beforeCreatedAt: number | null,
  beforeId: string | null,
  query: string | null,
  fromMs: number | null,
  toMs: number | null,
  action: string | null,
) => Promise<AuditEntry[]>

const defaultFetcher: ActivityFetcher = (communityId, limit, beforeCreatedAt, beforeId, query, fromMs, toMs, action) =>
  services.auditList(communityId, limit, beforeCreatedAt, beforeId, query, fromMs, toMs, action)

function startOfDay(iso: string): number {
  if (!iso) return 0
  const d = new Date(`${iso}T00:00:00`)
  return Number.isFinite(d.getTime()) ? d.getTime() : 0
}

function endOfDay(iso: string): number {
  if (!iso) return 0
  const d = new Date(`${iso}T23:59:59.999`)
  return Number.isFinite(d.getTime()) ? d.getTime() : 0
}

function messageOf(e: unknown): string {
  return String((e as { message?: string })?.message ?? e)
}

export function ActivityStream({
  communityId,
  fetchPage = defaultFetcher,
}: {
  communityId: string | null
  fetchPage?: ActivityFetcher
}) {
  const [state, setState] = useState<ActivityStreamState>(initialActivityState)
  const [filters, setFilters] = useState<ActivityFilters>(EMPTY_ACTIVITY_FILTERS)
  const [draft, setDraft] = useState<ActivityFilters>(EMPTY_ACTIVITY_FILTERS)
  const stateRef = useRef(state)
  const filtersRef = useRef(filters)
  const inflight = useRef(false)
  const geracao = useRef(0)

  const commit = useCallback((next: ActivityStreamState) => {
    stateRef.current = next
    setState(next)
  }, [])

  const pedir = useCallback(() => {
    if (inflight.current) return
    const req = nextActivityRequest(stateRef.current)
    if (!req) return
    const started = beginActivityRequest(stateRef.current)
    if (!started) return
    inflight.current = true
    const gen = geracao.current
    commit(started)
    void (async () => {
      const cursor: AuditCursor | null = req.cursor
      const p = activityFilterParams(filtersRef.current)
      try {
        const page = await fetchPage(req.communityId, ACTIVITY_PAGE_LIMIT, cursor?.createdAt ?? null, cursor?.id ?? null, p.query, p.fromMs, p.toMs, p.action)
        if (gen !== geracao.current) return
        commit(applyActivityPage(stateRef.current, page, ACTIVITY_PAGE_LIMIT))
      } catch (e) {
        if (gen !== geracao.current) return
        commit(failActivityLoad(stateRef.current, messageOf(e)))
      } finally {
        inflight.current = false
      }
    })()
  }, [commit, fetchPage])

  const aplicarFiltros = useCallback(() => {
    geracao.current += 1
    inflight.current = false
    filtersRef.current = draft
    setFilters(draft)
    const base = { ...initialActivityState(), communityId: stateRef.current.communityId }
    commit(base)
    pedir()
  }, [commit, draft, pedir])

  const limparFiltros = useCallback(() => {
    geracao.current += 1
    inflight.current = false
    filtersRef.current = EMPTY_ACTIVITY_FILTERS
    setFilters(EMPTY_ACTIVITY_FILTERS)
    setDraft(EMPTY_ACTIVITY_FILTERS)
    commit({ ...initialActivityState(), communityId: stateRef.current.communityId })
    pedir()
  }, [commit, pedir])

  useEffect(() => {
    inflight.current = false
    geracao.current += 1
    filtersRef.current = EMPTY_ACTIVITY_FILTERS
    setFilters(EMPTY_ACTIVITY_FILTERS)
    setDraft(EMPTY_ACTIVITY_FILTERS)
    commit(selectActivityCommunity(stateRef.current, communityId))
    if (communityId) pedir()
  }, [communityId, pedir, commit])

  const visiveis = filterActivityEntries(state.items, filters)

  if (state.status === 'idle') {
    return (
      <div style={{ padding: ui.lg }}>
        <EmptyState
          icon="history"
          title="Nenhuma comunidade selecionada"
          hint="Selecione um servidor para ver o histórico de ações da moderação."
        />
      </div>
    )
  }

  if (state.status === 'denied') {
    return (
      <div style={{ padding: ui.lg }}>
        <Notice tone="warning" icon="lock">
          Sem permissão para ver o histórico desta comunidade. Apenas dono e moderadores acessam.
        </Notice>
      </div>
    )
  }

  return (
    <div style={{ padding: ui.lg, display: 'flex', flexDirection: 'column', gap: ui.md }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: ui.sm }}>
        <strong style={{ color: ui.heading, flex: 1 }}>Histórico do servidor</strong>
        <Button icon="refresh" onClick={pedir} disabled={state.status === 'loading' || state.status === 'loadingMore'} busy={state.status === 'loading' || state.status === 'loadingMore'}>
          Atualizar
        </Button>
      </div>

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'minmax(140px, 2fr) minmax(110px, 1fr) minmax(110px, 1fr) minmax(130px, 1fr) auto',
          gap: ui.sm,
          alignItems: 'end',
        }}
      >
        <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: ui.muted }}>
          Buscar
          <input
            type="search"
            value={draft.query}
            maxLength={80}
            placeholder="autor, alvo, motivo…"
            onChange={(e) => setDraft((d) => ({ ...d, query: e.target.value }))}
            onKeyDown={(e) => { if (e.key === 'Enter') aplicarFiltros() }}
            style={{ background: ui.input, border: `1px solid ${ui.border}`, borderRadius: ui.radius, color: ui.text, padding: '7px 9px' }}
          />
        </label>
        <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: ui.muted }}>
          Categoria
          <select
            value={draft.category}
            onChange={(e) => setDraft((d) => ({ ...d, category: e.target.value as ActivityCategory | '' }))}
            style={{ background: ui.input, border: `1px solid ${ui.border}`, borderRadius: ui.radius, color: ui.text, padding: '7px 9px' }}
          >
            <option value="">Todas</option>
            <option value="moderacao">Moderação</option>
            <option value="membros">Membros e cargos</option>
            <option value="canais">Canais</option>
            <option value="servidor">Servidor</option>
          </select>
        </label>
        <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: ui.muted }}>
          De
          <input
            type="date"
            value={draft.fromMs ? new Date(draft.fromMs).toISOString().slice(0, 10) : ''}
            onChange={(e) => setDraft((d) => ({ ...d, fromMs: startOfDay(e.target.value) }))}
            style={{ background: ui.input, border: `1px solid ${ui.border}`, borderRadius: ui.radius, color: ui.text, padding: '7px 9px' }}
          />
        </label>
        <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: ui.muted }}>
          Até
          <input
            type="date"
            value={draft.toMs ? new Date(draft.toMs).toISOString().slice(0, 10) : ''}
            onChange={(e) => setDraft((d) => ({ ...d, toMs: endOfDay(e.target.value) }))}
            style={{ background: ui.input, border: `1px solid ${ui.border}`, borderRadius: ui.radius, color: ui.text, padding: '7px 9px' }}
          />
        </label>
        <div style={{ display: 'flex', gap: ui.xs }}>
          <Button onClick={aplicarFiltros} disabled={state.status === 'loading'}>Filtrar</Button>
          {hasActivityFilters(filters) && (
            <Button onClick={limparFiltros} variant="ghost">Limpar</Button>
          )}
        </div>
      </div>

      <div role="status" aria-live="polite" style={helpStyle}>
        {state.status === 'loading'
          ? 'Carregando histórico…'
          : state.status === 'loadingMore'
            ? 'Carregando mais…'
            : `${visiveis.length} registro(s) exibido(s) — ${state.items.length} carregado(s)`}
      </div>

      {state.status === 'error' && state.error && (
        <Notice tone="danger" icon="warn">
          {state.error}
        </Notice>
      )}

      {visiveis.length === 0 && state.status !== 'loading' && state.status !== 'error' ? (
        <EmptyState
          icon="history"
          title={hasActivityFilters(filters) ? 'Nenhum registro com esses filtros' : 'Nenhuma ação registrada'}
          hint={hasActivityFilters(filters)
            ? 'Ajuste a busca, a categoria ou o período e tente de novo.'
            : 'Aqui aparecem ações de moderação: banimentos, silenciamentos, avisos e mudanças de regras.'}
        />
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: ui.sm }}>
          {visiveis.map((e) => (
            <div
              key={e.id}
              style={{
                background: ui.surface,
                border: `1px solid ${ui.border}`,
                borderRadius: ui.radius,
                padding: ui.md,
                display: 'flex',
                flexDirection: 'column',
                gap: ui.xs,
              }}
            >
              <div style={{ fontSize: 13, color: ui.text }}>{describeAuditEntry(e)}</div>
              {e.reason && <div style={{ fontSize: 12, color: ui.muted }}>Motivo: {e.reason}</div>}
              <span style={{ fontSize: 11, color: ui.muted }}>{formatActivityTime(e.created_at)}</span>
            </div>
          ))}
          {state.hasMore && state.status !== 'loading' && (
            <Button onClick={pedir} disabled={state.status === 'loadingMore'} busy={state.status === 'loadingMore'} full>
              Carregar mais
            </Button>
          )}
        </div>
      )}
    </div>
  )
}
