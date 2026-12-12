import test from 'node:test'
import assert from 'node:assert/strict'

import {
  appBudgetSummary,
  appIsGranted,
  appVersionLabel,
  permissionDescription,
  permissionLabel,
  publisherShort,
  sanitizeGrants,
} from '../src/services/appsView.ts'
import type { AppLimitsView, InstalledAppView } from '../src/services/models.ts'

const limits: AppLimitsView = {
  storage_bytes: 16 * 1024 * 1024,
  net_daily_bytes: 4 * 1024 * 1024,
  cpu_ms_per_min: 30_000,
  memory_bytes: 64 * 1024 * 1024,
}

const app: InstalledAppView = {
  id: 'kanban',
  name: 'Kanban',
  version: '1.2.0',
  publisher_fp: 'abcdef123456',
  declared: ['channels.read', 'storage.kv'],
  granted: ['channels.read'],
  entry: 'main.js',
  files: { 'main.js': 'a'.repeat(64) },
  limits,
  installed_at: 1,
}

test('resumo de limites informa armazenamento, rede, CPU e memória', () => {
  const s = appBudgetSummary(limits)
  assert.match(s, /16,0 MB/)
  assert.match(s, /4,00 MB\/dia/)
  assert.match(s, /30 s\/min/)
  assert.match(s, /64,0 MB/)
})

test('concessões ficam limitadas ao manifesto e sem duplicata', () => {
  assert.deepEqual(
    sanitizeGrants(['a', 'b'], ['b', 'x', 'b', 'a']),
    ['b', 'a'],
  )
  assert.deepEqual(sanitizeGrants([], ['a']), [])
})

test('descrição de permissão vem do catálogo e tem fallback honesto', () => {
  const cat = [{ name: 'channels.read', description: 'lista canais' }]
  assert.equal(permissionDescription('channels.read', cat), 'lista canais')
  assert.equal(permissionDescription('net.p2p', cat), 'permissão desconhecida')
  assert.match(permissionLabel('channels.read', cat), /channels\.read — lista canais/)
})

test('publisher curto não inventa identidade e versão usa nome + versão', () => {
  assert.equal(publisherShort('abcdef123456'), 'abcdef12…')
  assert.equal(publisherShort('abc'), 'abc')
  assert.equal(appVersionLabel(app), 'Kanban 1.2.0')
  assert.equal(appIsGranted(app, 'channels.read'), true)
  assert.equal(appIsGranted(app, 'storage.kv'), false)
})
