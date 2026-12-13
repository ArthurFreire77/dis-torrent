import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  computeAppActivity,
  shouldAnnouncePresence,
  PRESENCE_HEARTBEAT_MS,
  PRESENCE_FORCE_GAP_MS,
} from '../src/services/presenceSync.ts'

describe('atividade do app para presença', () => {
  it('aba escondida é segundo plano em qualquer plataforma', () => {
    assert.equal(computeAppActivity({ hidden: true, hasFocus: true, mobile: false }), 'background')
    assert.equal(computeAppActivity({ hidden: true, hasFocus: false, mobile: true }), 'background')
  })

  it('mobile visível é ativo mesmo sem hasFocus (teclado/overlay)', () => {
    assert.equal(computeAppActivity({ hidden: false, hasFocus: false, mobile: true }), 'active')
  })

  it('desktop visível sem foco continua segundo plano', () => {
    assert.equal(computeAppActivity({ hidden: false, hasFocus: false, mobile: false }), 'background')
    assert.equal(computeAppActivity({ hidden: false, hasFocus: true, mobile: false }), 'active')
  })
})

describe('reanúncio de presença', () => {
  const now = 1_000_000

  it('primeiro anúncio sempre sai', () => {
    assert.equal(
      shouldAnnouncePresence({ previous: { status: null, atMs: 0 }, next: 'online', nowMs: now }),
      true,
    )
  })

  it('mesmo status sem força respeita o heartbeat', () => {
    const previous = { status: 'online' as const, atMs: now }
    assert.equal(
      shouldAnnouncePresence({ previous, next: 'online', nowMs: now + PRESENCE_HEARTBEAT_MS - 1 }),
      false,
    )
    assert.equal(
      shouldAnnouncePresence({ previous, next: 'online', nowMs: now + PRESENCE_HEARTBEAT_MS }),
      true,
    )
  })

  it('retomada força o mesmo status de volta ao peer', () => {
    const previous = { status: 'online' as const, atMs: now - PRESENCE_FORCE_GAP_MS - 1 }
    assert.equal(
      shouldAnnouncePresence({ previous, next: 'online', nowMs: now, force: true }),
      true,
    )
  })

  it('vários eventos de retomada juntos não repetem o IPC', () => {
    const previous = { status: 'online' as const, atMs: now - 500 }
    assert.equal(
      shouldAnnouncePresence({ previous, next: 'online', nowMs: now, force: true }),
      false,
    )
  })

  it('mudança de status anuncia mesmo dentro da janela de força', () => {
    const previous = { status: 'online' as const, atMs: now - 100 }
    assert.equal(
      shouldAnnouncePresence({ previous, next: 'idle', nowMs: now, force: false }),
      true,
    )
  })
})
