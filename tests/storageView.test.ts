// Visão de armazenamento/dispositivos (Partes 7 e 15): funções puras.
import test from 'node:test'
import assert from 'node:assert/strict'
import type { DeviceView, StorageContributionView, StorageGuardView } from '../src/services/models.ts'
import {
  CONTRIBUTION_DEFAULT_GB,
  clampContributionGb,
  contributionLabel,
  deviceStateLabel,
  effectiveContributionGb,
  formatBytes,
  guardPressure,
  shortDeviceId,
  sortDevices,
  utilizationPercent,
} from '../src/services/storageView.ts'

function device(overrides: Partial<DeviceView> = {}): DeviceView {
  return {
    device_id: 'dev-abcdef1234567890',
    name: 'Notebook',
    owner_fp: 'owner',
    device_pubkey_hex: 'aa'.repeat(32),
    added_at: 1,
    last_seen: 2,
    revoked_at: null,
    ...overrides,
  }
}

function guard(overrides: Partial<StorageGuardView> = {}): StorageGuardView {
  return {
    contribution_bytes: 1 << 30,
    contribution_configured: true,
    per_owner_cap_bytes: 1 << 30,
    per_server_cap_bytes: 1 << 28,
    reserved_bytes: 0,
    remote_used_bytes: 0,
    own_used_bytes: 0,
    free_bytes: 1 << 30,
    utilization: 0,
    per_owner: [],
    server_allocations: [],
    ...overrides,
  }
}

test('contribuição fica entre 1 e 10 GB e arredonda para meio GB', () => {
  assert.equal(clampContributionGb(0), 1)
  assert.equal(clampContributionGb(-5), 1)
  assert.equal(clampContributionGb(3.26), 3.5)
  assert.equal(clampContributionGb(99), 10)
  assert.equal(clampContributionGb(Number.NaN), 1)
})

test('contribuição começa em 1 GB e não mostra "não configurada"', () => {
  assert.equal(CONTRIBUTION_DEFAULT_GB, 1)
  assert.equal(effectiveContributionGb(null), 1)
  const base: StorageContributionView = {
    configured: false,
    gb: 0,
    bytes: 0,
    min_gb: 1,
    max_gb: 10,
  }
  assert.equal(effectiveContributionGb(base), 1)
  assert.equal(contributionLabel(null), '1,00 GB (1,0 GB) (padrão)')
  assert.equal(contributionLabel(base), '1,00 GB (1,0 GB) (padrão)')
  assert.doesNotMatch(contributionLabel(base), /não configurada/i)
  assert.match(
    contributionLabel({ ...base, configured: true, gb: 2, bytes: 2 << 30 }),
    /2,00 GB \(2,0 GB\)/,
  )
  // Valor fora da faixa nunca vira orçamento inválido na tela.
  assert.equal(effectiveContributionGb({ ...base, configured: true, gb: 99 }), 10)
})

test('bytes e percentual não prometem barra sem orçamento', () => {
  assert.equal(formatBytes(0), '0 B')
  assert.equal(formatBytes(1024), '1,00 KB')
  assert.equal(formatBytes(10 * 1024 * 1024), '10,0 MB')
  assert.equal(utilizationPercent(null), null)
  assert.equal(utilizationPercent(guard({ utilization: -1 })), null)
  assert.equal(utilizationPercent(guard({ utilization: 0.756 })), 76)
  assert.equal(utilizationPercent(guard({ utilization: 2 })), 100)
})

test('pressão do Storage Guard separa atenção de cheio', () => {
  assert.equal(guardPressure(null), 'desconhecido')
  assert.equal(guardPressure(guard({ utilization: 0.1 })), 'ok')
  assert.equal(guardPressure(guard({ utilization: 0.8 })), 'atencao')
  assert.equal(guardPressure(guard({ utilization: 0.99 })), 'cheio')
})

test('estado do dispositivo reflete revogação e idade real', () => {
  const agora = 10_000_000_000
  assert.equal(deviceStateLabel(device({ revoked_at: 5 }), agora), 'revogado')
  assert.equal(deviceStateLabel(device({ last_seen: agora - 1_000 }), agora), 'ativo agora')
  assert.equal(deviceStateLabel(device({ last_seen: agora - 3_600_000 }), agora), 'visto hoje')
  assert.equal(
    deviceStateLabel(device({ last_seen: agora - 2 * 24 * 3_600_000 }), agora),
    'visto nesta semana',
  )
  assert.equal(
    deviceStateLabel(device({ last_seen: agora - 30 * 24 * 3_600_000 }), agora),
    'inativo',
  )
})

test('ordenação coloca este aparelho primeiro e revogados por último', () => {
  const self = device({ device_id: 'self', name: 'Aqui', last_seen: 1 })
  const ativo = device({ device_id: 'ativo', last_seen: 9_000 })
  const revogado = device({ device_id: 'revogado', revoked_at: 3, last_seen: 9_500 })
  const ordem = sortDevices([revogado, ativo, self], 'self').map((d) => d.device_id)
  assert.deepEqual(ordem, ['self', 'ativo', 'revogado'])
})

test('id curto não expõe o identificador inteiro', () => {
  assert.equal(shortDeviceId('dev-abcdef1234567890'), 'dev-ab…7890')
  assert.equal(shortDeviceId('curto'), 'curto')
  assert.equal(shortDeviceId(''), '')
})
