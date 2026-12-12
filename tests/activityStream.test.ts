// Testes do Activity Stream (DI Etapa 5): state machine pura de paginação.
// Fixtures aqui são dados de teste, não registros reais.
import test from 'node:test'
import assert from 'node:assert/strict'
import type { AuditEntry } from '../src/services/models.ts'
import {
  ACTIVITY_CATEGORY_ACTIONS,
  ACTIVITY_PAGE_LIMIT,
  EMPTY_ACTIVITY_FILTERS,
  activityCategory,
  activityFilterParams,
  applyActivityPage,
  beginActivityRequest,
  describeAuditEntry,
  failActivityLoad,
  filterActivityEntries,
  hasActivityFilters,
  initialActivityState,
  isActivityPermissionError,
  nextActivityRequest,
  selectActivityCommunity,
  shortFingerprint,
} from '../src/services/activityStream.ts'

let seq = 0
function entry(overrides: Partial<AuditEntry> = {}): AuditEntry {
  seq += 1
  return {
    id: `aud_${String(seq).padStart(3, '0')}`,
    community_id: 'c1',
    actor_fp: 'actorfp0001',
    action: 'ban',
    target_fp: 'targetfp0001',
    reason: 'teste',
    created_at: seq * 1000,
    ...overrides,
  }
}

function pagina(n: number, baseTs: number): AuditEntry[] {
  return Array.from({ length: n }, (_, i) => entry({ created_at: baseTs - i * 10 }))
}

test('primeira página: carrega, marca hasMore e cursor do último item', () => {
  const comSelecionada = selectActivityCommunity(initialActivityState(), 'c1')
  assert.equal(comSelecionada.communityId, 'c1')
  assert.equal(comSelecionada.items.length, 0)
  assert.equal(comSelecionada.status, 'idle')

  const req = nextActivityRequest(comSelecionada)
  assert.ok(req)
  assert.equal(req.communityId, 'c1')
  assert.equal(req.cursor, null)

  const emVoo = beginActivityRequest(comSelecionada)
  assert.ok(emVoo)
  assert.equal(emVoo!.status, 'loading')

  const pagina1 = pagina(3, 10_000)
  const pronta = applyActivityPage(emVoo!, pagina1, 3)
  assert.equal(pronta.status, 'ready')
  assert.equal(pronta.items.length, 3)
  assert.equal(pronta.hasMore, true)
  assert.deepEqual(pronta.cursor, { createdAt: pagina1[2].created_at, id: pagina1[2].id })
})

test('segunda página: cursor correto, dedupe por id e sem duplicar itens', () => {
  const base = initialActivityState()
  const pagina1 = pagina(ACTIVITY_PAGE_LIMIT, 50_000)
  let st = applyActivityPage(beginActivityRequest(selectActivityCommunity(base, 'c1'))!, pagina1, ACTIVITY_PAGE_LIMIT)

  const req2 = nextActivityRequest(st)
  assert.ok(req2)
  assert.deepEqual(req2.cursor, { createdAt: pagina1[pagina1.length - 1].created_at, id: pagina1[pagina1.length - 1].id })

  const emVoo2 = beginActivityRequest(st)
  assert.ok(emVoo2)
  assert.equal(emVoo2!.status, 'loadingMore')

  const pagina2 = [pagina1[pagina1.length - 1], ...pagina(5, 40_000)]
  st = applyActivityPage(emVoo2!, pagina2, ACTIVITY_PAGE_LIMIT)
  assert.equal(st.items.length, ACTIVITY_PAGE_LIMIT + 5)
  const ids = new Set(st.items.map((e) => e.id))
  assert.equal(ids.size, st.items.length)
  assert.deepEqual(st.cursor, { createdAt: pagina2[pagina2.length - 1].created_at, id: pagina2[pagina2.length - 1].id })
  assert.equal(st.hasMore, false)
})

test('fim da lista: página menor que o limite fecha a paginação', () => {
  let st = applyActivityPage(beginActivityRequest(selectActivityCommunity(initialActivityState(), 'c1'))!, pagina(3, 9_000), 3)
  assert.equal(st.hasMore, true)

  st = applyActivityPage(beginActivityRequest(st)!, [], 3)
  assert.equal(st.status, 'ready')
  assert.equal(st.items.length, 3)
  assert.equal(st.hasMore, false)
  assert.equal(nextActivityRequest(st), null)
})

test('erro preserva itens já carregados e permite tentar de novo', () => {
  const pagina1 = pagina(3, 8_000)
  let st = applyActivityPage(beginActivityRequest(selectActivityCommunity(initialActivityState(), 'c1'))!, pagina1, 3)

  st = failActivityLoad(beginActivityRequest(st)!, 'rede caiu')
  assert.equal(st.status, 'error')
  assert.equal(st.error, 'rede caiu')
  assert.equal(st.items.length, 3)
  assert.ok(nextActivityRequest(st))

  st = applyActivityPage(beginActivityRequest(st)!, pagina(2, 7_000), 50)
  assert.equal(st.status, 'ready')
  assert.equal(st.items.length, 5)
  assert.equal(st.hasMore, false)
  assert.equal(nextActivityRequest(st), null)

  // erro na primeira página também permite retry com itens vazios
  const vazio = failActivityLoad(beginActivityRequest(selectActivityCommunity(initialActivityState(), 'c1'))!, 'timeout')
  assert.equal(vazio.status, 'error')
  assert.ok(nextActivityRequest(vazio))
})

test('permissão negada: estado próprio, distinto de erro de rede, bloqueia nova requisição', () => {
  const msg = 'sem permissão para ver o histórico'
  assert.ok(isActivityPermissionError(msg))
  assert.ok(!isActivityPermissionError('rede indisponível'))

  let st = failActivityLoad(beginActivityRequest(selectActivityCommunity(initialActivityState(), 'c1'))!, msg)
  assert.equal(st.status, 'denied')
  assert.notEqual(st.status, 'error')
  assert.equal(nextActivityRequest(st), null)
  assert.equal(beginActivityRequest(st), null)

  // negado com itens pré-carregados também preserva e trava
  st = applyActivityPage(beginActivityRequest(selectActivityCommunity(initialActivityState(), 'c1'))!, pagina(2, 6_000), 2)
  st = failActivityLoad(beginActivityRequest(st)!, msg)
  assert.equal(st.status, 'denied')
  assert.equal(st.items.length, 2)
  assert.equal(nextActivityRequest(st), null)
})

test('chamada concorrente bloqueada e nada carrega sem comunidade', () => {
  const selecionada = selectActivityCommunity(initialActivityState(), 'c1')
  const primeira = beginActivityRequest(selecionada)
  assert.ok(primeira)
  assert.equal(nextActivityRequest(primeira!), null)
  assert.equal(beginActivityRequest(primeira!), null)

  const semComunidade = initialActivityState()
  assert.equal(nextActivityRequest(semComunidade), null)
  assert.equal(beginActivityRequest(semComunidade), null)

  // troca para outra comunidade reinicia itens e cursor
  const troca = selectActivityCommunity(primeira!, 'c2')
  assert.equal(troca.communityId, 'c2')
  assert.equal(troca.items.length, 0)
  assert.equal(troca.cursor, null)
  // mesma comunidade não recarrega sozinha
  assert.equal(selectActivityCommunity(troca, 'c2'), troca)
  assert.deepEqual(selectActivityCommunity(initialActivityState(), null), initialActivityState())
})

test('fluxo completo com fetcher falso: chamadas, cursor e sem duplicação', async () => {
  const chamadas: Array<{ communityId: string; limit: number; beforeCreatedAt: number | null; beforeId: string | null }> = []
  const LIMITE = 2
  const paginas = [pagina(2, 5_000), [/* vazia: fim */]]
  let i = 0
  const fetcher = (communityId: string, limit: number, beforeCreatedAt: number | null, beforeId: string | null) => {
    chamadas.push({ communityId, limit, beforeCreatedAt, beforeId })
    return Promise.resolve(paginas[i++] ?? [])
  }

  const rodar = async () => {
    let st = selectActivityCommunity(initialActivityState(), 'c1')
    for (;;) {
      const req = nextActivityRequest(st)
      if (!req) break
      const comecou = beginActivityRequest(st)
      if (!comecou) break
      const page = await fetcher(req.communityId, LIMITE, req.cursor?.createdAt ?? null, req.cursor?.id ?? null)
      st = applyActivityPage(comecou, page, LIMITE)
    }
    return st
  }

  const fim = await rodar()
  assert.equal(chamadas.length, 2)
  assert.equal(chamadas[0].beforeCreatedAt, null)
  assert.equal(chamadas[0].beforeId, null)
  assert.equal(chamadas[0].communityId, 'c1')
  assert.equal(chamadas[0].limit, LIMITE)
  assert.equal(chamadas[1].beforeCreatedAt, paginas[0][1].created_at)
  assert.equal(chamadas[1].beforeId, paginas[0][1].id)
  assert.equal(fim.status, 'ready')
  assert.equal(fim.items.length, 2)
  assert.equal(fim.hasMore, false)
})

test('descrição legível e fingerprint nunca aparece completo', () => {
  const e = entry({ actor_fp: 'abcdef1234567890', action: 'ban', target_fp: 'ffff000011112222' })
  const d = describeAuditEntry(e)
  assert.ok(d.includes('abcdef12…'))
  assert.ok(d.includes('ffff0000…'))
  assert.ok(!d.includes('abcdef1234567890'))
  assert.ok(!d.includes('ffff000011112222'))
  assert.ok(d.includes('baniu'))

  assert.equal(describeAuditEntry(entry({ actor_fp: 'abcdef1234567890', action: 'rules', target_fp: '' })), 'abcdef12… atualizou as regras do servidor')
  assert.equal(describeAuditEntry(entry({ actor_fp: 'abcdef1234567890', action: 'acao_nova', target_fp: '' })), 'abcdef12… acao_nova')
  assert.equal(describeAuditEntry(entry({ actor_fp: '', target_fp: '' })), 'alguém baniu')
  assert.equal(shortFingerprint('curto'), 'curto')
  assert.equal(shortFingerprint(''), '')
})

test('categorias do filtro cobrem ações conhecidas sem inventar evento', () => {
  assert.equal(activityCategory('ban'), 'moderacao')
  assert.equal(activityCategory(' UNMUTE '), 'moderacao')
  assert.equal(activityCategory('rules'), 'servidor')
  assert.equal(activityCategory('channel_create'), 'canais')
  assert.equal(activityCategory('role'), 'membros')
  assert.equal(activityCategory('evento_novo'), 'outros')
  assert.ok(ACTIVITY_CATEGORY_ACTIONS.canais.includes('pin'))
})

test('filtro local combina busca, período e categoria', () => {
  const itens = [
    entry({ actor_fp: 'alice', action: 'ban', reason: 'spam', created_at: 1_000 }),
    entry({ actor_fp: 'bob', action: 'rules', reason: 'regras novas', created_at: 2_000 }),
    entry({ actor_fp: 'carol', action: 'mute', reason: 'flood', created_at: 3_000 }),
  ]
  assert.equal(filterActivityEntries(itens, EMPTY_ACTIVITY_FILTERS).length, 3)
  assert.deepEqual(
    filterActivityEntries(itens, { ...EMPTY_ACTIVITY_FILTERS, query: 'FLOOD' }).map((e) => e.actor_fp),
    ['carol'],
  )
  assert.deepEqual(
    filterActivityEntries(itens, { ...EMPTY_ACTIVITY_FILTERS, category: 'moderacao' }).map((e) => e.action),
    ['ban', 'mute'],
  )
  assert.deepEqual(
    filterActivityEntries(itens, { ...EMPTY_ACTIVITY_FILTERS, fromMs: 1_500, toMs: 2_500 }).map((e) => e.action),
    ['rules'],
  )
  assert.equal(
    filterActivityEntries(itens, { ...EMPTY_ACTIVITY_FILTERS, query: 'spam', category: 'canais' }).length,
    0,
  )
})

test('parâmetros do backend: categoria vira lista de ações e vazios viram null', () => {
  assert.deepEqual(activityFilterParams(EMPTY_ACTIVITY_FILTERS), {
    query: null,
    fromMs: null,
    toMs: null,
    action: null,
  })
  assert.equal(hasActivityFilters(EMPTY_ACTIVITY_FILTERS), false)
  assert.equal(hasActivityFilters({ ...EMPTY_ACTIVITY_FILTERS, query: 'x' }), true)

  const p = activityFilterParams({
    query: '  alice  ',
    fromMs: 10,
    toMs: 20,
    category: 'moderacao',
  })
  assert.equal(p.query, 'alice')
  assert.equal(p.fromMs, 10)
  assert.equal(p.toMs, 20)
  assert.equal(p.action, 'ban,unban,kick,mute,unmute,warn')
})
