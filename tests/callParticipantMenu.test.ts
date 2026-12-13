import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const menu = readFileSync('src/components/calls/CallParticipantMenu.tsx', 'utf8')
const tile = readFileSync('src/components/calls/CallTile.tsx', 'utf8')
const grid = readFileSync('src/components/calls/CallTilesGrid.tsx', 'utf8')
const mobileStage = readFileSync('src/mobile/MobileCallStage.tsx', 'utf8')
const screenStage = readFileSync('src/components/calls/ScreenStage.tsx', 'utf8')
const themeShell = readFileSync('src/designs/ThemeShell.tsx', 'utf8')
const mobileShell = readFileSync('src/mobile/MobileShell.tsx', 'utf8')
const viewPrefs = readFileSync('src/services/callViewPrefs.ts', 'utf8')

test('o menu traz todos os itens pedidos (menos o código de verificação)', () => {
  for (const label of [
    'Volume do usuário',
    'Volume da tela',
    'Apps',
    'Silenciar',
    'Silenciar efeitos sonoros',
    'Desativar vídeo',
    'Convidar para o servidor',
    'Desfazer amizade',
    'Ignorar',
    'Bloquear',
  ]) {
    assert.ok(menu.includes(label), `falta o item "${label}"`)
  }
  assert.doesNotMatch(menu, /Ver Código de Verificação|Código de Verifica/i)
})

test('o volume do usuário vai até 200% e usa o motor de playback existente', () => {
  assert.match(menu, /max=\{MAX_PARTICIPANT_VOLUME\}/)
  assert.match(menu, /saveParticipantPlaybackSettings/)
  assert.match(menu, /applyMountedParticipantPlayback/)
  assert.match(menu, /volumeBoostSupported/)
})

test('voz, tela e efeitos têm chaves independentes no menu', () => {
  assert.match(menu, /voice: `p:\$\{fp\}`/)
  assert.match(menu, /screen: `s:\$\{fp\}`/)
  assert.match(menu, /fx: `fx:\$\{fp\}`/)
})

test('Ignorar é um atalho: oculta vídeo e silencia os três canais', () => {
  assert.match(menu, /function alternarIgnorar/)
  assert.match(menu, /for \(const slot of \['voice', 'screen', 'fx'\] as SoundSlot\[\]\)/)
  assert.match(menu, /update\(slot, \{ muted: ligar \}\)/)
  assert.match(menu, /onVideoOffChange\(ligar\)/)
})

test('o clique direito abre o menu pelo card, não por um listener global', () => {
  assert.match(tile, /onContextMenu=\{\(event\) => \{/)
  assert.match(tile, /onOpenMenu\(tile, \{ x: event\.clientX, y: event\.clientY \}\)/)
  assert.match(tile, /if \(tile\.isLocal \|\| !onOpenMenu\) return/)
  assert.match(screenStage, /onContextMenu=\{\(event\) => \{/)
  assert.match(screenStage, /onOpenMenu\(tile, \{ x: event\.clientX, y: event\.clientY \}\)/)
})

test('toque ganha um botão de opções no card e na tela cheia', () => {
  assert.match(tile, /touch && !tile\.isLocal && onOpenMenu/)
  assert.match(tile, /aria-label=\{`Opções de \$\{tile\.label\}`\}/)
  assert.match(screenStage, /onOpenMenu && !tile\.isLocal/)
})

test('a grade repassa o menu para os cards', () => {
  assert.match(grid, /onOpenMenu\?: \(tile: CallTile, at: \{ x: number; y: number \}\) => void/)
  assert.match(grid, /onOpenMenu=\{onOpenMenu\}/)
  assert.match(mobileStage, /onOpenMenu\?: \(tile: CallTile, at: \{ x: number; y: number \}\) => void/)
  assert.match(mobileStage, /onOpenMenu=\{onOpenMenu\}/)
})

test('as duas cascas montam o menu e ligam aos cards', () => {
  for (const [name, source] of [['ThemeShell', themeShell], ['MobileShell', mobileShell]] as const) {
    assert.match(source, /<CallParticipantMenu/, `${name} precisa renderizar o menu`)
    assert.match(source, /onOpenMenu=/, `${name} precisa alimentar os cards`)
    assert.match(source, /view: callViewPrefs/, `${name} precisa aplicar o vídeo oculto`)
    assert.match(source, /saveCallViewPrefs/, `${name} precisa persistir a escolha`)
    assert.match(source, /menuAppsForBots/, `${name} precisa montar o submenu Apps`)
  }
})

test('o vídeo oculto é preferência local, não mensagem para o peer', () => {
  assert.doesNotMatch(viewPrefs, /from '\.\/|from "\.\//, 'o serviço não pode depender de rede/API')
  assert.doesNotMatch(viewPrefs, /messageSend|sendChannelMessage|friendBlock|friendRemove/)
})

test('desativar vídeo remove o <video> e mostra um selo honesto', () => {
  assert.match(tile, /tile\.videoHidden/)
  assert.match(tile, /VÍDEO OCULTO/)
  assert.match(tile, /Icons\.eyeOff/)
  assert.match(tile, /'vídeo desativado por você'/)
})
