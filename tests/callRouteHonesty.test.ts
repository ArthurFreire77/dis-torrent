import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const manager = readFileSync('src/services/callManager.ts', 'utf8')
const badge = readFileSync('src/components/CallPhaseBadge.tsx', 'utf8')
const stage = readFileSync('src/components/calls/VoiceStage.tsx', 'utf8')
const shell = readFileSync('src/designs/ThemeShell.tsx', 'utf8')
const mobile = readFileSync('src/mobile/MobileShell.tsx', 'utf8')

test('sem par ICE o selo assume "sem rota", não "Conectando…" eterno', () => {
  assert.match(badge, /Sem rota de mídia/, 'o selo tem um rótulo honesto')
  assert.match(badge, /noRoute\?: boolean/, 'o selo recebe a condição de rota perdida')
  assert.match(stage, /noRoute/, 'o palco do canal repassa a condição')
  assert.match(shell, /noRoute=\{!!activeCall\.routeLost/, 'o painel desktop repassa a condição')
  assert.match(mobile, /noRoute=\{!!activeCall\.routeLost/, 'o painel móvel repassa a condição')
})

test('o watchdog de conexão marca rota perdida antes de prorrogar', () => {
  const bloco = manager.slice(manager.indexOf('private onConnectWatchdogFire'))
  const trecho = bloco.slice(0, 3200)
  const rotaPerdida = trecho.indexOf('this.setRouteLost(true)')
  const prorrogacao = trecho.indexOf('this.connectWatchdogGrants++')
  assert.ok(rotaPerdida >= 0, 'existe a marcação de rota perdida')
  assert.ok(prorrogacao > rotaPerdida, 'marca antes das prorrogações de 20s')
})

test('canal de voz sem rota não é encerrado nem fica preso em Reconectando…', () => {
  const bloco = manager.slice(manager.indexOf('private startReconnectWatchdog'))
  const trecho = bloco.slice(0, 2800)
  assert.doesNotMatch(
    trecho,
    /if \(callId && callId\.startsWith\('voice-'\)\) return/,
    'o watchdog não pode pular o canal de voz',
  )
  assert.match(trecho, /if \(this\.isCollectiveCall\(st\)\)/, 'o canal de voz tem tratamento próprio')
  assert.match(trecho, /setRouteLost\(true\)/, 'assume a falta de rota')
  const vozInicio = trecho.indexOf('if (this.isCollectiveCall(st))')
  const vozAteLeave = trecho.slice(vozInicio, trecho.indexOf('void this.leave()', vozInicio))
  assert.match(vozAteLeave, /return/, 'o ramo do canal de voz termina sem expulsar ninguém')
})

test('rota volta a "conectado" quando a mídia conecta', () => {
  const apply = manager.slice(manager.indexOf('private applyPhase'))
  assert.match(apply.slice(0, 900), /if \(next === 'connected'\)[\s\S]{0,160}st\.routeLost = false/)
})

test('o painel oferece ações para sair do "sem rota"', () => {
  assert.match(manager, /async retryRoute\(\): Promise<boolean>/, 'existe a ação de tentar de novo')
  assert.match(manager, /this\.restartIceAll\(st\.callId, true\)/, 'o retry refaz o ICE')
  assert.match(shell, /callManager\.retryRoute\(\)/, 'o painel desktop chama o retry')
  assert.match(shell, /callManager\.setRelayMode\(true, 'manual'\)/, 'o modo compatibilidade deixou de ser inalcançável')
  assert.match(shell, /callManager\.setRelayMode\(false\)/, 'dá para desligar o modo compatibilidade')
  assert.match(shell, /call-route-lost/, 'o aviso é visível no painel')
  assert.match(mobile, /callManager\.retryRoute\(\)/, 'o móvel também oferece tentar de novo')
  assert.match(mobile, /callManager\.setRelayMode\(true, 'manual'\)/, 'o móvel também oferece compatibilidade')
})
