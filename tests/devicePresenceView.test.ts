import assert from 'node:assert/strict'
import test from 'node:test'
import {
  devicePresenceState,
  devicePresenceStatusLabel,
  presenceAgeLabel,
  presenceVisibilityLabel,
  PRESENCE_VISIBILITY_OPTIONS,
} from '../src/services/devicePresence.ts'

test('visibilidade de presença cobre os três modos e o padrão é contatos', () => {
  assert.deepEqual(
    PRESENCE_VISIBILITY_OPTIONS.map((o) => o.value),
    ['contacts', 'friends', 'nobody'],
  )
  assert.equal(presenceVisibilityLabel('contacts'), 'Contatos')
  assert.equal(presenceVisibilityLabel('friends'), 'Só amigos')
  assert.equal(presenceVisibilityLabel('nobody'), 'Ninguém')
  assert.equal(presenceVisibilityLabel('desconhecido' as any), 'Contatos')
})

test('status por aparelho usa os quatro estados da especificação', () => {
  assert.equal(devicePresenceStatusLabel('online'), 'Online')
  assert.equal(devicePresenceStatusLabel('idle'), 'Ausente')
  assert.equal(devicePresenceStatusLabel('dnd'), 'Ocupado')
  assert.equal(devicePresenceStatusLabel('offline'), 'Offline')
  assert.equal(devicePresenceStatusLabel('inventado'), 'Offline')
})

test('frescor do aparelho não promove sessão antiga a confirmada', () => {
  const now = 1_000_000
  assert.equal(devicePresenceState(now - 5_000, now), 'confirmed')
  assert.equal(devicePresenceState(now - 61_000, now), 'estimated')
  assert.equal(devicePresenceState(now - 91_000, now), 'stale')
  assert.equal(devicePresenceState(0, now), 'stale')
  assert.equal(devicePresenceState(undefined, now), 'stale')
})

test('idade curta é humana e nunca fica negativa', () => {
  const now = 10_000_000
  assert.equal(presenceAgeLabel(now - 1_000, now), 'agora')
  assert.equal(presenceAgeLabel(now - 20_000, now), 'há 20 s')
  assert.equal(presenceAgeLabel(now - 120_000, now), 'há 2 min')
  assert.equal(presenceAgeLabel(now - 7_200_000, now), 'há 2 h')
  assert.equal(presenceAgeLabel(now + 5_000, now), 'agora')
  assert.equal(presenceAgeLabel(0, now), 'sem sessão')
})
