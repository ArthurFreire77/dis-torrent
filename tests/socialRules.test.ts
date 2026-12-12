import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  canCallPeer,
  canOpenConversation,
  contactBadge,
  conversationMatchesFilter,
  effectivePresence,
  introState,
  isPresenceOnline,
  pendingRequestsCount,
  presenceFreshness,
  relationOf,
  resolvePresence,
} from '../src/services/socialRules.ts'

test('relação traduz cada status persistido', () => {
  const me = 'aaaaaaaaaaaa'
  assert.equal(relationOf(null, me), 'none')
  assert.equal(relationOf({ fp: me, status: 'accepted' }, me), 'self')
  assert.equal(relationOf({ fp: 'bbbbbbbbbbbb', status: 'accepted' }, me), 'friend')
  assert.equal(relationOf({ fp: 'bbbbbbbbbbbb', status: 'blocked' }, me), 'blocked')
  assert.equal(relationOf({ fp: 'bbbbbbbbbbbb', status: 'pending_in' }, me), 'request_in')
  assert.equal(relationOf({ fp: 'bbbbbbbbbbbb', status: 'pending_out' }, me), 'request_out')
  assert.equal(relationOf({ fp: 'bbbbbbbbbbbb', status: 'rejected' }, me), 'none')
})

test('contato elegível abre conversa; desconhecido e bloqueado não', () => {
  assert.equal(canOpenConversation({ relation: 'friend' }), true)
  assert.equal(canOpenConversation({ relation: 'none', sharedGroup: true }), true)
  assert.equal(canOpenConversation({ relation: 'none', sharedCommunity: true }), true)
  assert.equal(canOpenConversation({ relation: 'none' }), false, 'desconhecido não pode')
  assert.equal(canOpenConversation({ relation: 'blocked', sharedGroup: true }), false)
  assert.equal(canOpenConversation({ relation: 'self' }), false)
})

test('limite de três mensagens: contagem, esgotamento e liberação', () => {
  const first = introState({ isFriend: false, used: 0 })
  assert.equal(first.remaining, 3)
  assert.equal(first.blocked, false)
  assert.match(first.hint ?? '', /3 mensagens/)

  const second = introState({ isFriend: false, used: 2 })
  assert.equal(second.remaining, 1)
  assert.match(second.hint ?? '', /3/)

  const exhausted = introState({ isFriend: false, used: 3 })
  assert.equal(exhausted.remaining, 0)
  assert.equal(exhausted.blocked, true)
  assert.match(exhausted.hint ?? '', /solicitação/i)

  const friend = introState({ isFriend: true, used: 99 })
  assert.equal(friend.unlimited, true)
  assert.equal(friend.blocked, false)
  assert.equal(friend.hint, null, 'amigo não vê faixa de limite')
})

test('contador acima do limite é limitado, nunca negativo', () => {
  const st = introState({ isFriend: false, used: -5 })
  assert.equal(st.remaining, 3)
  assert.equal(introState({ isFriend: false, used: 999 }).remaining, 0)
})

test('badge do contato diz a relação real', () => {
  assert.equal(contactBadge({ relation: 'friend' }), 'amigo')
  assert.equal(contactBadge({ relation: 'request_in' }), 'solicitação')
  assert.equal(contactBadge({ relation: 'request_out' }), 'solicitado')
  assert.equal(contactBadge({ relation: 'blocked' }), 'bloqueado')
  assert.equal(contactBadge({ relation: 'none', sharedGroup: true }), 'mesmo grupo')
  assert.equal(contactBadge({ relation: 'none', sharedCommunity: true }), 'mesmo servidor')
  assert.equal(contactBadge({ relation: 'none' }), 'contato')
})

test('presença: invisível não vira online só por estar conectado', () => {
  assert.equal(effectivePresence({ connected: true }), 'online')
  assert.equal(effectivePresence({ connected: true, chosen: 'invisible' }), 'invisible')
  assert.equal(effectivePresence({ connected: true, chosen: 'idle' }), 'idle')
  assert.equal(effectivePresence({ connected: true, chosen: 'dnd' }), 'dnd')
  assert.equal(
    effectivePresence({ connected: false, chosen: 'online' }),
    'offline',
    'sem link não há como conversar: offline vence o status escolhido',
  )
})

test('só pedidos recebidos contam como pendentes', () => {
  assert.equal(
    pendingRequestsCount([
      { fp: 'a', status: 'pending_in' },
      { fp: 'b', status: 'pending_out' },
      { fp: 'c', status: 'accepted' },
      { fp: 'd', status: 'pending_in' },
    ]),
    2,
  )
})

test('presença "online" para a UI não acende com invisível', () => {
  assert.equal(isPresenceOnline({ connected: true }), true)
  assert.equal(isPresenceOnline({ connected: true, chosen: 'idle' }), true)
  assert.equal(isPresenceOnline({ connected: true, chosen: 'dnd' }), true)
  assert.equal(
    isPresenceOnline({ connected: true, chosen: 'invisible' }),
    false,
    'invisível é conexão válida, mas não é o verde',
  )
  assert.equal(isPresenceOnline({ connected: false, chosen: 'online' }), false)
  assert.equal(
    isPresenceOnline({ connected: true, chosen: 'offline' }),
    false,
    'invisível chega como offline no fio e não pode acender verde',
  )
  assert.equal(isPresenceOnline({ connected: true, chosen: 'status-inventado' }), false)
  assert.equal(isPresenceOnline({ connected: true, chosen: 'online' }), true)
})

test('frescor de presença separa confirmada, estimada e obsoleta', () => {
  const now = 1_000_000
  assert.equal(presenceFreshness({ updatedAt: now - 5_000, now }), 'confirmed')
  assert.equal(presenceFreshness({ updatedAt: now - 60_000, now }), 'confirmed', 'no limite de dois heartbeats ainda vale')
  assert.equal(presenceFreshness({ updatedAt: now - 60_001, now }), 'estimated')
  assert.equal(presenceFreshness({ updatedAt: now - 90_000, now }), 'estimated', 'no limite do TTL ainda é estimada')
  assert.equal(presenceFreshness({ updatedAt: now - 90_001, now }), 'stale')
  assert.equal(presenceFreshness({ updatedAt: 0, now }), 'stale', 'nunca recebida não é confirmada')
  assert.equal(presenceFreshness({ now }), 'stale')
  assert.equal(presenceFreshness({ updatedAt: now + 1_000, now }), 'confirmed', 'evento recém-recebido não pode virar estimado')
})

test('presença combinada não promove offline intencional nem esconde estimativa', () => {
  const now = 1_000_000
  const recente = now - 5_000
  const velho = now - 70_000
  const expirado = now - 120_000

  assert.deepEqual(resolvePresence({ connected: false, chosen: 'online', updatedAt: recente, now }), { status: 'offline', estimated: false })
  assert.deepEqual(resolvePresence({ connected: true, chosen: 'online', updatedAt: recente, now }), { status: 'online', estimated: false })
  assert.deepEqual(resolvePresence({ connected: true, chosen: 'online', updatedAt: velho, now }), { status: 'online', estimated: true })
  assert.deepEqual(resolvePresence({ connected: true, chosen: 'idle', updatedAt: velho, now }), { status: 'idle', estimated: true })

  assert.deepEqual(
    resolvePresence({ connected: true, chosen: 'offline', updatedAt: recente, now }),
    { status: 'offline', estimated: false },
    'invisível anuncia offline e não pode virar online por causa do link',
  )
  assert.deepEqual(
    resolvePresence({ connected: true, chosen: 'offline', updatedAt: expirado, now }),
    { status: 'online', estimated: true },
    'offline antigo é TTL vencido, não anúncio intencional',
  )
  assert.deepEqual(resolvePresence({ connected: true }), { status: 'online', estimated: true })
  assert.deepEqual(
    resolvePresence({ connected: true, chosen: 'status-inventado', updatedAt: recente, now }),
    { status: 'offline', estimated: false },
    'status desconhecido não acende verde',
  )
})

test('filtros de conversa separam amigos, contatos, grupos e todos', () => {
  const amigos = ['aaaaaaaaaaaa']
  const dmAmigo = { kind: 'dm', peerFp: 'aaaaaaaaaaaa' }
  const dmContato = { kind: 'dm', peerFp: 'bbbbbbbbbbbb' }
  const grupo = { kind: 'group', peerFp: '' }
  const base = { friendFps: amigos }

  assert.equal(conversationMatchesFilter({ ...dmAmigo, ...base, filter: 'todos' }), true)
  assert.equal(conversationMatchesFilter({ ...grupo, ...base, filter: 'todos' }), true)

  assert.equal(conversationMatchesFilter({ ...dmAmigo, ...base, filter: 'amigos' }), true)
  assert.equal(conversationMatchesFilter({ ...dmContato, ...base, filter: 'amigos' }), false)
  assert.equal(conversationMatchesFilter({ ...grupo, ...base, filter: 'amigos' }), false)

  assert.equal(conversationMatchesFilter({ ...dmContato, ...base, filter: 'contatos' }), true)
  assert.equal(conversationMatchesFilter({ ...dmAmigo, ...base, filter: 'contatos' }), false)
  assert.equal(conversationMatchesFilter({ ...grupo, ...base, filter: 'contatos' }), false)

  assert.equal(conversationMatchesFilter({ ...grupo, ...base, filter: 'grupos' }), true)
  assert.equal(conversationMatchesFilter({ ...dmAmigo, ...base, filter: 'grupos' }), false)
  assert.equal(conversationMatchesFilter({ ...dmContato, ...base, filter: 'grupos' }), false)
})

test('chamada 1:1 só com amizade aceita', () => {
  assert.equal(canCallPeer('friend').ok, true)
  for (const rel of ['request_in', 'request_out', 'none', 'blocked', 'self'] as const) {
    const r = canCallPeer(rel)
    assert.equal(r.ok, false, `${rel} não pode ligar`)
    assert.ok(r.reason && r.reason.length > 0, `${rel} precisa explicar o motivo`)
  }
  assert.match(canCallPeer('request_out').reason ?? '', /aceita/)
})
