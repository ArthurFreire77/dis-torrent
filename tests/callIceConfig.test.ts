import test from 'node:test'
import assert from 'node:assert/strict'
import {
  getIceConfig,
  getIceConfigSummary,
  getIceServers,
  hasRelayConfigured,
  parseTurnUrl,
  splitIceUrls,
  TURN_URL_KEY,
} from '../src/services/callIce.ts'
import { setCallPrivacyForIce } from '../src/services/callIcePrivacy.ts'
import { applyRelayModeInfo } from '../src/services/relayMode.ts'

const g = globalThis as any
let previousStorage: any

function installStorageWithTurn(value: string): void {
  previousStorage = g.localStorage
  const map = new Map<string, string>()
  if (value) map.set(TURN_URL_KEY, value)
  g.localStorage = {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => { map.set(k, String(v)) },
    removeItem: (k: string) => { map.delete(k) },
    clear: () => map.clear(),
    key: () => null,
    length: 0,
  }
}

function restoreStorage(): void {
  if (previousStorage === undefined) delete g.localStorage
  else g.localStorage = previousStorage
}

function turnUrls(list: ReturnType<typeof getIceServers>): string[] {
  return list
    .map((s) => (Array.isArray(s.urls) ? s.urls.join(' ') : String(s.urls ?? '')))
    .filter((u) => /turns?:/i.test(u))
}

test('parseTurnUrl extrai credenciais embutidas e transporte', () => {
  const parsed = parseTurnUrl('turn:alice:p%40ss@turn.example.com:3478?transport=tcp')
  assert.ok(parsed)
  assert.equal(parsed?.url, 'turn:turn.example.com:3478?transport=tcp')
  assert.equal(parsed?.username, 'alice')
  assert.equal(parsed?.credential, 'p@ss')
  assert.equal(parsed?.transport, 'tcp')
})

test('parseTurnUrl normaliza turn:// e turns://', () => {
  assert.equal(parseTurnUrl('turn://turn.example.com:3478')?.url, 'turn:turn.example.com:3478')
  assert.equal(parseTurnUrl('turns://turn.example.com:5349')?.url, 'turns:turn.example.com:5349')
})

test('parseTurnUrl recusa esquema/host inválidos', () => {
  assert.equal(parseTurnUrl('http://turn.example.com'), null)
  assert.equal(parseTurnUrl('turn:'), null)
  assert.equal(parseTurnUrl('turn:host com espaço:3478'), null)
  assert.equal(parseTurnUrl(''), null)
})

test('splitIceUrls aceita vírgula, ponto e vírgula e quebra de linha', () => {
  assert.deepEqual(splitIceUrls('turn:a:1, turn:b:2;\nstun:c:3'), ['turn:a:1', 'turn:b:2', 'stun:c:3'])
  assert.deepEqual(splitIceUrls(''), [])
})

test('TURN configurado só por URL usa as credenciais embutidas, não credenciais inventadas', () => {
  setCallPrivacyForIce('normal')
  try {
    installStorageWithTurn('turn:alice:s3cret@turn.example.com:3478')
    const servers = getIceServers()
    const turn = servers.filter((s) => /turns?:/i.test(String(s.urls)))
    assert.equal(turn.length, 1)
    assert.equal(turn[0].urls, 'turn:turn.example.com:3478')
    assert.equal(turn[0].username, 'alice')
    assert.equal(turn[0].credential, 's3cret')
    assert.ok(!servers.some((s) => s.username === 'distorrent'), 'o app não deve inventar usuário TURN')
  } finally {
    restoreStorage()
    setCallPrivacyForIce(null)
  }
})

test('TURN sem credenciais é anunciado sem usuário/senha (o servidor decide)', () => {
  setCallPrivacyForIce('normal')
  try {
    installStorageWithTurn('turn:turn.example.com:3478')
    const turn = getIceServers().filter((s) => /turns?:/i.test(String(s.urls)))
    assert.equal(turn.length, 1)
    assert.equal(turn[0].username, undefined)
    assert.equal(turn[0].credential, undefined)
  } finally {
    restoreStorage()
    setCallPrivacyForIce(null)
  }
})

test('URLs TURN repetidas são deduplicadas', () => {
  setCallPrivacyForIce('normal')
  try {
    installStorageWithTurn('turn:turn.example.com:3478, turn:turn.example.com:3478')
    assert.equal(turnUrls(getIceServers()).length, 1)
  } finally {
    restoreStorage()
    setCallPrivacyForIce(null)
  }
})

test('getIceConfig nunca força relay e mantém host/STUN disponíveis', () => {
  setCallPrivacyForIce('normal')
  try {
    const cfg = getIceConfig()
    assert.equal(cfg.iceTransportPolicy, 'all')
    assert.equal(cfg.bundlePolicy, 'max-bundle')
    assert.equal(cfg.rtcpMuxPolicy, 'require')
    assert.ok(Array.isArray(cfg.iceServers))
    assert.ok((cfg.iceServers ?? []).some((s) => /stun:/i.test(String(s.urls))))
  } finally {
    setCallPrivacyForIce(null)
  }
})

test('resumo de ICE mostra STUN público e ausência de TURN', () => {
  setCallPrivacyForIce('normal')
  try {
    const summary = getIceConfigSummary()
    assert.ok(summary.stun >= 3)
    assert.equal(summary.turn, 0)
    assert.equal(summary.relayConfigured, false)
    assert.equal(summary.policy, 'all')
    assert.ok(summary.notes.some((n) => /sem TURN próprio/.test(n)))
  } finally {
    setCallPrivacyForIce(null)
  }
})

test('resumo reconhece TURN configurado', () => {
  setCallPrivacyForIce('normal')
  try {
    installStorageWithTurn('turn:alice:s3cret@turn.example.com:3478')
    const summary = getIceConfigSummary()
    assert.equal(summary.turn, 1)
    assert.equal(summary.relayConfigured, true)
    assert.ok(!summary.notes.some((n) => /sem TURN próprio/.test(n)))
  } finally {
    restoreStorage()
    setCallPrivacyForIce(null)
  }
})

test('modo somente direto remove o TURN da configuração e avisa', () => {
  setCallPrivacyForIce('normal')
  try {
    installStorageWithTurn('turn:alice:s3cret@turn.example.com:3478')
    applyRelayModeInfo({ mode: 'direct', effective_mode: 'direct', relay_enabled: false, reason: null })
    assert.equal(turnUrls(getIceServers()).length, 0)
    const summary = getIceConfigSummary()
    assert.equal(summary.directOnly, true)
    assert.equal(summary.turn, 0)
    assert.ok(summary.notes.some((n) => /somente direto/.test(n)))
  } finally {
    applyRelayModeInfo({ mode: 'auto', effective_mode: 'auto', relay_enabled: true, reason: null })
    restoreStorage()
    setCallPrivacyForIce(null)
  }
})

test('privacidade proxy mantém o TURN do usuário e remove STUN público', () => {
  setCallPrivacyForIce('proxy')
  try {
    installStorageWithTurn('turn:alice:s3cret@turn.example.com:3478')
    const servers = getIceServers()
    assert.equal(turnUrls(servers).length, 1, 'TURN do usuário é escolha explícita e continua')
    assert.ok(!servers.some((s) => /stun:/i.test(String(s.urls))), 'STUN público vazaria o IP')
  } finally {
    restoreStorage()
    setCallPrivacyForIce(null)
  }
})

test('hasRelayConfigured distingue STUN de TURN', () => {
  assert.equal(hasRelayConfigured([{ urls: 'stun:stun.example.com:3478' }]), false)
  assert.equal(hasRelayConfigured([{ urls: 'turn:turn.example.com:3478' }]), true)
  assert.equal(hasRelayConfigured([{ urls: 'turns:turn.example.com:5349' }]), true)
  assert.equal(hasRelayConfigured([]), false)
})
