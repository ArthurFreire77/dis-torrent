// Recursos do dispositivo (DI 12): rótulos e linhas puras, sem inventar sensor.
import test from 'node:test'
import assert from 'node:assert/strict'
import type { ResourcePolicy, ResourceSample } from '../src/services/models.ts'
import {
  formatPercent,
  loadColor,
  loadLabel,
  policySummary,
  resourceRows,
} from '../src/services/resourceView.ts'

function sample(overrides: Partial<ResourceSample> = {}): ResourceSample {
  return {
    cpu_pct: null,
    ram_pct: null,
    battery_pct: null,
    battery_charging: null,
    net_kbps: null,
    online: null,
    concurrent_ops: null,
    storage_free_bytes: null,
    storage_total_bytes: null,
    ...overrides,
  }
}

function policy(overrides: Partial<ResourcePolicy> = {}): ResourcePolicy {
  return {
    load: 'normal',
    sync_interval_multiplier: 1,
    max_transfers: 4,
    discovery_enabled: true,
    background_paused: false,
    ...overrides,
  }
}

test('rótulo e cor da carga', () => {
  assert.equal(loadLabel('normal'), 'Normal')
  assert.equal(loadLabel('elevated'), 'Elevada')
  assert.equal(loadLabel('saturated'), 'Saturada')
  assert.equal(loadColor('saturated'), '#ff9c9c')
})

test('percentual ausente é travessão, não zero', () => {
  assert.equal(formatPercent(null), '—')
  assert.equal(formatPercent(Number.NaN), '—')
  assert.equal(formatPercent(41.6), '42%')
})

test('sem amostra não há linhas', () => {
  assert.deepEqual(resourceRows(null), [])
})

test('amostra vazia mostra sensores ausentes como travessão', () => {
  const rows = resourceRows(sample())
  assert.equal(rows.find((r) => r.id === 'cpu')?.value, '—')
  assert.equal(rows.find((r) => r.id === 'storage')?.value, '—')
  assert.equal(rows.find((r) => r.id === 'battery')?.value, '—')
})

test('linhas refletem o que foi observado', () => {
  const rows = resourceRows(
    sample({
      cpu_pct: 25,
      ram_pct: 60,
      battery_pct: 80,
      battery_charging: true,
      online: false,
      storage_free_bytes: 2 * 1024 ** 3,
      storage_total_bytes: 10 * 1024 ** 3,
      concurrent_ops: 3,
    }),
  )
  assert.equal(rows.find((r) => r.id === 'cpu')?.value, '25%')
  assert.equal(rows.find((r) => r.id === 'ram')?.value, '60%')
  assert.match(rows.find((r) => r.id === 'battery')?.value ?? '', /80%.*carregando/)
  assert.equal(rows.find((r) => r.id === 'network')?.value, 'Offline')
  assert.match(rows.find((r) => r.id === 'storage')?.value ?? '', /livres de/)
})

test('resumo da política explica só o que mudou', () => {
  assert.match(policySummary(policy()), /Sem redução/)
  const s = policySummary(
    policy({
      load: 'saturated',
      sync_interval_multiplier: 4,
      max_transfers: 1,
      discovery_enabled: false,
      background_paused: true,
    }),
  )
  assert.match(s, /4×/)
  assert.match(s, /1 transferência/)
  assert.match(s, /descoberta pausada/)
  assert.match(s, /tarefas de fundo pausadas/)
})
