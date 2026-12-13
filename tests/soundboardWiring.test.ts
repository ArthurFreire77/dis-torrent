import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, test } from 'node:test'

// Fio do soundboard: garante que o botão não volte a ser só estado.

const callManager = readFileSync(new URL('../src/services/callManager.ts', import.meta.url), 'utf8')
const soundboard = readFileSync(new URL('../src/services/soundboard.ts', import.meta.url), 'utf8')
const panel = readFileSync(new URL('../src/components/calls/SoundboardPanel.tsx', import.meta.url), 'utf8')
const shell = readFileSync(new URL('../src/designs/ThemeShell.tsx', import.meta.url), 'utf8')
const mobile = readFileSync(new URL('../src/mobile/MobileShell.tsx', import.meta.url), 'utf8')
const rust = readFileSync(new URL('../src-tauri/src/commands_sound.rs', import.meta.url), 'utf8')

describe('soundboard: mixagem na chamada', () => {
  test('WebRTC manda efeitos numa trilha própria e o relay grava voz/efeitos separados', () => {
    assert.match(callManager, /ensureSoundboardSink\(\)/, 'cria o nó de mixagem')
    assert.match(callManager, /createMediaStreamDestination\(\)/, 'usa Web Audio')
    assert.match(callManager, /addTrack\(track, stream\)/, 'WebRTC cria a m-line de efeitos com addTrack')
    const fxRecorder = callManager.slice(callManager.indexOf('private ensureRelayFxRecorder'))
    assert.match(fxRecorder.slice(0, 1400), /const stream = this\.fxDestination\?\.stream/, 'relay grava só os efeitos')
    assert.match(fxRecorder.slice(0, 1400), /track: 'fx'/, 'chunk de efeitos é identificado no relay')
    assert.doesNotMatch(
      fxRecorder.slice(0, 1400),
      /state\?\.muted/,
      'mute do microfone não pode silenciar os efeitos que eu envio',
    )
    assert.match(callManager, /playSound\(/, 'o painel chama playSound')
  })

  test('mute também desliga o retorno local, mas não a trilha de efeitos enviada', () => {
    assert.match(callManager, /applyMuteToAudioStreams\(\[this\.sfxDestination\.stream\], !!this\.state\?\.muted\)/)
    const mute = callManager.slice(callManager.indexOf('toggleMute()'), callManager.indexOf('toggleDeafen()'))
    assert.match(mute, /this\.sfxDestination\?\.stream/)
    assert.doesNotMatch(mute, /\bfxDestination/, 'efeitos que já saíram não podem ser cortados pelo mute do mic')
  })

  test('mute do microfone não desliga a trilha independente de efeitos', () => {
    const mute = callManager.slice(callManager.indexOf('toggleMute()'), callManager.indexOf('toggleDeafen()'))
    assert.doesNotMatch(mute, /\bfxDestination/)
    assert.match(callManager, /stopSoundboard\(true\)/, 'troca de mic preserva a stream de efeitos')
  })

  test('ofertas e answers anunciam fxStreamId/fxTrackId quando a m-line existe', () => {
    const serialize = callManager.slice(callManager.indexOf('private serializeDescription'))
    assert.match(serialize.slice(0, 900), /fxStreamId/)
    assert.match(serialize.slice(0, 900), /fxTrackId/)
    assert.match(serialize.slice(0, 900), /this\.fxSignaled\.add\(pc\)/, 'marca que a m-line já foi sinalizada')
    assert.match(callManager, /remoteFxStreamIds\.get\(fp\) === st\.id/)
    assert.match(callManager, /remoteFxTrackIds\.get\(fp\) === e\.track\.id/, 'fallback por track id')
  })

  test('não troca a track de áudio da TELA pela de efeitos', () => {
    assert.match(
      callManager,
      /s\.track\?\.kind === 'audio' && s !== screenSender && s !== fxSender/,
      'o sender da tela não pode ser sequestrado pelo soundboard',
    )
  })

  test('limpeza fecha o contexto e desliga o sink', () => {
    assert.match(callManager, /private stopSoundboard\(preserveFx = false\)/)
    assert.match(callManager, /try \{ this\.stopSoundboard\(\) \}/, 'cleanup chama stopSoundboard')
  })

  test('sink é revalidado quando o microfone morre ou é trocado', () => {
    assert.match(
      callManager,
      /this\.sfxDestination && this\.fxDestination && this\.sfxMicTrack === mic\) \{/,
      'sem revalidar, o efeito tocava num grafo que ninguém enviava',
    )
    assert.match(callManager, /this\.sfxMicTrack = mic/, 'guarda a track usada pelo sink')
  })

  test('sem mic o som toca só local (a UI avisa, não mente)', () => {
    assert.match(callManager, /soundboardLive\(\)/, 'expõe o estado real do sink')
    assert.match(panel, /microfone fechado/, 'avisa que tocou só para você')
  })

  test('quem atende ou entra na sala prepara o sink antes de criar os PCs', () => {
    const accept = callManager.slice(
      callManager.indexOf('private async acceptInboundInner'),
      callManager.indexOf('private syncRelayToState'),
    )
    assert.ok(
      accept.indexOf('ensureSoundboardSink()') > 0
        && accept.indexOf('ensureSoundboardSink()') < accept.indexOf('ensureMediaOnAllPCs()'),
      'o destino de efeitos precisa existir antes da negociação inicial',
    )
    const room = callManager.slice(callManager.indexOf('async enterRoom'), callManager.indexOf('private cleanup'))
    assert.ok(
      room.indexOf('ensureSoundboardSink()') > 0
        && room.indexOf('ensureSoundboardSink()') < room.indexOf('this.createPC('),
      'quem entra depois também anuncia a m-line de efeitos',
    )
  })

  test('PC criado depois do sink ganha a m-line de efeitos, não a track mixada na voz', () => {
    const attach = callManager.slice(callManager.indexOf('private attachLocalStreamToPC'))
    assert.doesNotMatch(
      attach.slice(0, 2200),
      /addTrack\(mixed/,
      'a voz não pode sair mixada com efeitos',
    )
    assert.match(attach.slice(0, 3600), /mixSoundboardIntoPeers\(\)/, 'reforça em todos os PCs')
    const mix = callManager.slice(callManager.indexOf('private mixSoundboardIntoPeers'))
    assert.match(mix.slice(0, 900), /publishEffectsIntoPeers\(\)/, 'WebRTC publica a trilha própria')
    const prepare = callManager.slice(callManager.indexOf('private prepareFxSender'))
    assert.match(prepare.slice(0, 900), /pc\.addTrack\(track, stream\)/)
    assert.match(prepare.slice(0, 900), /this\.fxSenders\.set\(pc, sender\)/)
  })

  test('renegocia quando a m-line de efeitos ainda não foi sinalizada', () => {
    const publish = callManager.slice(callManager.indexOf('private async publishEffectsIntoPeers'))
    assert.match(publish.slice(0, 1200), /this\.fxSignaled\.has\(pc\)/, 'não duplica renegociação')
    assert.match(publish.slice(0, 1200), /pc\.signalingState !== 'stable'/, 'respeita o estado do PC')
    assert.match(publish.slice(0, 1200), /marcarRenegociacaoPendente\(fp, 'new'\)/)
    assert.match(publish.slice(0, 1200), /await this\.renegotiate\(fp, pc\)/)
  })

  test('respondente publica efeitos na primeira answer e só toca depois de preparar a m-line', () => {
    // Bug real: `addTransceiver` deixava o transceiver sem mid no respondente;
    // o Chrome criava outro na answer e o efeito só saía (tarde) após renegociar.
    const prepare = callManager.slice(callManager.indexOf('private prepareFxSender'))
    assert.match(prepare.slice(0, 900), /pc\.addTrack\(track, stream\)/)
    assert.doesNotMatch(prepare.slice(0, 900), /pc\.addTransceiver\(/)
    const play = callManager.slice(callManager.indexOf('async playSound'), callManager.indexOf('soundboardLive()'))
    const prepara = play.indexOf('await this.publishEffectsIntoPeers()')
    const toca = play.lastIndexOf('soundboard.play(meta')
    assert.ok(prepara > 0 && prepara < toca, 'o som não pode começar antes de publicar a m-line')
  })

  test('o sink existe mesmo sem microfone', () => {
    const sink = callManager.slice(callManager.indexOf('private ensureSoundboardSink'))
    // O comentário cita o código antigo; o que vale é o código executável.
    const codigo = sink.slice(0, 1600).replace(/\/\/[^\n]*/g, '')
    assert.doesNotMatch(
      codigo,
      /if \(!mic\) return/,
      'sem mic ainda dá para tocar efeito para os peers',
    )
    assert.match(codigo, /if \(mic\) \{/, 'o mic entra só se existir')
  })
})

describe('soundboard: segurança do arquivo', () => {
  test('upload valida tamanho e magic bytes antes de decodificar', () => {
    const prepare = soundboard.slice(soundboard.indexOf('async prepare(file:'), soundboard.indexOf('let durationCtx'))
    assert.ok(prepare.indexOf('soundSizeError(file.size)') < prepare.indexOf('file.arrayBuffer()'))
    assert.ok(prepare.indexOf('checkSoundUpload({ bytes, name: file.name })') < prepare.indexOf('decodeDuration(bytes)'))
    assert.match(prepare, /decoded === null/)
  })

  test('Rust revalida magic bytes e tamanho, não confia na extensão', () => {
    assert.match(rust, /fn sniff_audio/)
    assert.match(rust, /MAX_SOUND_BYTES/)
    assert.match(rust, /MAX_SOUND_SECONDS/)
    assert.match(rust, /"MZ"/, 'executável é citado como caso rejeitado')
  })

  test('download só por https e com teto de bytes', () => {
    assert.match(rust, /starts_with\("https:\/\/"\)/)
    assert.match(rust, /content_length\(\)/)
    assert.match(soundboard, /sound_download/)
  })

  test('id do som é validado antes de tocar o disco', () => {
    assert.match(rust, /id de som inválido/)
    assert.match(rust, /is_ascii_alphanumeric\(\) \|\| c == '-'/)
  })

  test('som não vira path traversal', () => {
    assert.doesNotMatch(rust, /std::fs::read\(&id\)/, 'nunca lê o id como caminho')
  })
})

describe('soundboard: UI presente nos dois shells', () => {
  test('desktop tem o botão e o painel', () => {
    assert.match(shell, /SoundboardPanel/)
    assert.match(shell, /setShowSoundboard/)
  })

  test('mobile também (antes só existia no desktop)', () => {
    assert.match(mobile, /SoundboardPanel/)
    assert.match(mobile, /mobile-soundboard/)
  })

  test('no celular o botão também fica na barra do microfone', () => {
    const canal = readFileSync(new URL('../src/mobile/MobileCallChannel.tsx', import.meta.url), 'utf8')
    const barra = canal.slice(canal.indexOf('if (inCall) {'))
    const mic = barra.indexOf('onClick={onToggleMute}')
    const efeitos = barra.indexOf('onClick={onSoundboard}')
    assert.ok(mic > 0, 'o microfone existe na barra')
    assert.ok(efeitos > mic, 'efeitos vêm depois do microfone')
    assert.match(barra, /icon="music"/)
  })

  test('o painel flutua na tela (não fica preso dentro de um popover escondido)', () => {
    assert.match(panel, /position: 'fixed'/, 'o painel antigo usava absolute dentro de uma div sem posição')
    assert.match(panel, /Escape/, 'Esc fecha o painel')
    assert.match(panel, /zIndex: 199/, 'camada de clique-fora fecha ao clicar fora')
    assert.match(panel, /onClose/, 'o backdrop usa o onClose recebido')
  })

  test('fechar ao clicar fora não escurece nem bloqueia a chamada', () => {
    const backdrop = panel.slice(panel.indexOf('zIndex: 199'))
    assert.match(backdrop.slice(0, 200), /background: 'transparent'/, 'sem fundo escuro sobre a chamada')
  })

  test('o botão de efeitos vive na barra de controles, junto do microfone', () => {
    const stage = readFileSync(new URL('../src/components/calls/VoiceStage.tsx', import.meta.url), 'utf8')
    const barra = stage.slice(stage.indexOf('{inCall ? ('))
    const mic = barra.indexOf('onClick={onToggleMute}')
    const efeitos = barra.indexOf('onClick={onSoundboard}')
    assert.ok(mic > 0, 'o botão de microfone existe na barra')
    assert.ok(efeitos > 0, 'o botão de efeitos existe na barra')
    assert.ok(
      efeitos > mic,
      'os efeitos vêm depois do microfone na mesma barra de controles',
    )
    assert.match(barra, /Icons\.music/, 'usa o ícone de música, não fones')
  })

  test('o botão de efeitos NÃO fica mais escondido no painel de extras', () => {
    assert.doesNotMatch(
      shell,
      /Efeitos<\/button>/,
      'o botão antigo (no painel de extras, que ficava oculto) foi removido',
    )
    assert.match(shell, /onSoundboard=/, 'o shell passa o botão para a barra da chamada')
  })

  test('todo botão de efeitos tem um painel montado no MESMO return', () => {
    // Bug real: no painel da conversa (variant dock) o clique alternava
    // `showSoundboard` e nenhum <SoundboardPanel /> existia — o ícone de música
    // não fazia nada. Para cada handler, precisa haver um painel depois dele.
    const ocorrencias = shell.split('onSoundboard=').length - 1
    const paineis = shell.split('<SoundboardPanel').length - 1
    assert.ok(ocorrencias >= 2, `esperava o botão no palco e no dock, achei ${ocorrencias}`)
    assert.ok(
      paineis >= ocorrencias,
      `há ${ocorrencias} botão(ões) e só ${paineis} painel(éis): um clique ficaria sem efeito`,
    )
    // O painel do dock fica logo depois do CallControlBar, não dentro do
    // painel de extras do palco.
    const dock = shell.indexOf('variant="dock"')
    assert.ok(dock > 0, 'o dock existe')
    const depoisDoDock = shell.slice(dock)
    assert.match(
      depoisDoDock.slice(0, 4000),
      /<SoundboardPanel\s+open=\{showSoundboard\}/,
      'o painel do dock precisa ser montado no mesmo return do botão',
    )
  })

  test('o canal não monta o painel duas vezes', () => {
    // O VoiceStage recebe `soundboard` como prop; o shell não pode repetir o
    // mesmo painel no bloco `extra` (dois painéis sobrepostos).
    const extra = shell.slice(shell.indexOf('extra={('))
    const trechoExtra = extra.slice(0, extra.indexOf(')}') + 2)
    assert.doesNotMatch(
      trechoExtra,
      /<SoundboardPanel/,
      'o painel duplicado do bloco extra foi removido',
    )
  })
})
