import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const painel = readFileSync('src/components/vault/StormVaultPanel.tsx', 'utf8')
const criacao = readFileSync('src/designs/auth/AuthScreens.tsx', 'utf8')
const migracao = readFileSync('src/components/vault/IdentityMigration.tsx', 'utf8')

test('aparelho com conta só oferece o papel de origem na migração', () => {
  assert.match(painel, /<IdentityMigration palette=\{t\} sourceOnly \/>/)
  assert.doesNotMatch(painel, /<IdentityMigration palette=\{t\} \/>/)
})

test('tela de criar conta continua sendo o único lugar do dispositivo novo', () => {
  assert.match(criacao, /<IdentityMigration palette=\{palette\} hostOnly \/>/)
})

test('modo origem não renderiza o botão que abriria a migração como destino', () => {
  assert.match(migracao, /sourceOnly\?: boolean/)
  assert.match(migracao, /\{!sourceOnly && \(/)
})
