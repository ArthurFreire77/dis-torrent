import test from 'node:test'
import assert from 'node:assert/strict'
import { menuAppsForBots } from '../src/services/callMenuApps.ts'
import {
  defaultBotConfig,
  serializeBotConfig,
  type BotCommandDef,
} from '../src/services/botCommands.ts'
import type { BotView } from '../src/services/models.ts'

const ALVO = 'bbbbbbbbbbbb'

function command(admin: string, name: string, description?: string): BotCommandDef {
  return {
    name,
    admin,
    description,
    method: 'GET',
    url: '',
  }
}

function bot(commands: BotCommandDef[], overrides: Partial<BotView> = {}): BotView {
  const cfg = defaultBotConfig()
  cfg.commands = commands
  return {
    id: 'bot-1',
    community_id: 'c1',
    name: 'Moderador',
    discriminator: '0001',
    avatar: '',
    roleId: null,
    token: 'token',
    online: true,
    ownerFp: 'owner',
    createdAt: 0,
    config: serializeBotConfig(cfg),
    ...overrides,
  }
}

test('comando administrativo de membro vira uma entrada com o fingerprint', () => {
  const apps = menuAppsForBots([bot([command('mute', 'castigar', 'Silenciar 10 min')])], ALVO)
  assert.equal(apps.length, 1)
  assert.equal(apps[0].name, 'Moderador')
  assert.deepEqual(apps[0].commands, [
    { label: 'Silenciar 10 min', message: `!castigar ${ALVO}` },
  ])
})

test('sem descrição, o rótulo vem da ação nativa (nunca do nada)', () => {
  const apps = menuAppsForBots([bot([command('warn', 'aviso')])], ALVO)
  assert.equal(apps[0].commands[0].label, 'Registrar aviso')
})

test('ação que não é sobre um membro fica fora (limpar canal não é alvo)', () => {
  const apps = menuAppsForBots([bot([command('clear', 'limpar'), command('mute', 'mudo')])], ALVO)
  assert.deepEqual(apps[0].commands.map((c) => c.label), ['Silenciar por N minutos'])
})

test('comando desligado não aparece no menu', () => {
  const desligado: BotCommandDef = { ...command('mute', 'mudo'), enabled: false }
  assert.deepEqual(menuAppsForBots([bot([desligado])], ALVO), [])
})

test('bot offline ou sem config válida não inventa app', () => {
  assert.deepEqual(menuAppsForBots([bot([command('mute', 'mudo')], { online: false })], ALVO), [])
  assert.deepEqual(menuAppsForBots([bot([command('mute', 'mudo')], { config: '{quebrado' })], ALVO), [])
  assert.deepEqual(menuAppsForBots([bot([])], ALVO), [])
})

test('escopo de canal: bot preso a #c1 não aparece em #c2', () => {
  const cfg = defaultBotConfig()
  cfg.commands = [command('mute', 'mudo')]
  cfg.channels = ['c1']
  const preso = bot([], { config: serializeBotConfig(cfg) })
  assert.equal(menuAppsForBots([preso], ALVO, 'c1').length, 1)
  assert.deepEqual(menuAppsForBots([preso], ALVO, 'c2'), [])
  assert.equal(menuAppsForBots([preso], ALVO, undefined).length, 1, 'sem canal, não dá para excluir')
})

test('no máximo 8 comandos por bot', () => {
  const muitos = Array.from({ length: 12 }, (_, i) => command('mute', `mudo${i}`))
  const apps = menuAppsForBots([bot(muitos)], ALVO)
  assert.equal(apps[0].commands.length, 8)
})

test('alvo vazio devolve lista vazia', () => {
  assert.deepEqual(menuAppsForBots([bot([command('mute', 'mudo')])], ''), [])
})

test('config ausente (payload antigo) não derruba o menu', () => {
  assert.deepEqual(menuAppsForBots([bot([], { config: undefined })], ALVO), [])
  assert.deepEqual(menuAppsForBots(null, ALVO), [])
})
