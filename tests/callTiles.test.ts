import test from 'node:test'
import assert from 'node:assert/strict'
import {
  buildCallTiles,
  participantTileId,
  screenTileId,
  screenTileLabel,
  resolveTileId,
  sortTilesForPin,
  nextTileSelection,
  streamHasLiveVideo,
  tilesKey,
  type CallTileParticipantInput,
} from '../src/services/callTiles.ts'

function fakeStream(opts: { video?: boolean; live?: boolean; audioMuted?: boolean } = {}): MediaStream {
  const { video = true, live = true, audioMuted = false } = opts
  const tracks = video ? [{ kind: 'video', readyState: live ? 'live' : 'ended' }] : []
  return {
    id: `stream-${Math.random().toString(36).slice(2)}`,
    getVideoTracks: () => tracks,
    getAudioTracks: () => [{ kind: 'audio', readyState: 'live', muted: audioMuted }],
    getTracks: () => tracks,
  } as unknown as MediaStream
}

const ME = 'aaaaaaaaaaaa'
const PEER = 'bbbbbbbbbbbb'

test('chamada de VOZ remota tem audioStream mesmo sem video', () => {
  const stream = fakeStream({ video: false })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, nickname: 'Fepo', stream, cameraOn: false }],
  })
  const peer = tiles.find((t) => t.fp === PEER)
  assert.ok(peer, 'o quadrado do peer precisa existir')
  assert.equal(peer.stream, undefined, 'sem vídeo vivo não há <video>')
  assert.equal(
    peer.audioStream,
    stream,
    'sem audioStream o <audio> não é montado e a chamada fica muda',
  )
})

test('voz, efeitos e tela têm chaves independentes sem tile visual extra', () => {
  const voice = fakeStream({ video: false })
  const effects = fakeStream({ video: false })
  const screen = fakeStream({ video: true })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, nickname: 'Fepo', stream: voice, fxStream: effects, screenStream: screen, sharing: true }],
  })
  assert.equal(tiles.filter(t => !t.isLocal).length, 2)
  const person = tiles.find(t => t.kind === 'participant' && !t.isLocal)!
  assert.equal(person.audioStream, voice)
  assert.equal(person.effectsAudioStream, effects)
  assert.equal(person.audioKey, `p:${PEER}`)
  assert.equal(person.effectsAudioKey, `fx:${PEER}`)
  assert.equal(person.hasEffectsAudio, true)
  const screenTile = tiles.find(t => t.kind === 'screen')!
  assert.equal(screenTile.audioKey, `s:${PEER}`)
})

test('trilha de efeitos aparece mesmo antes do primeiro som (track muted)', () => {
  // O receptor fica `muted` até os dados chegarem; se o botão dependesse
  // disso, o mute de efeitos só apareceria depois de já ter tocado algo.
  const effects = fakeStream({ video: false, audioMuted: true })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, nickname: 'Fepo', fxStream: effects }],
  })
  const person = tiles.find((t) => t.fp === PEER)!
  assert.equal(person.hasEffectsAudio, true)
  assert.equal(person.effectsAudioStream, effects)
})

test('legado sem fxStream mantém apenas o controle combinado', () => {
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, stream: fakeStream({ video: false }) }],
  })
  assert.equal(tiles[0].hasEffectsAudio, false)
  assert.equal(tiles[0].effectsAudioStream, undefined)
})

test('relay sem fxStream ainda oferece o mute de efeitos por pessoa', () => {
  // No relay os efeitos viajam em chunks e não existe track no DOM; sem isso
  // o controle sumia justamente no modo compatibilidade.
  const tiles = buildCallTiles({
    myFp: ME,
    relayActive: true,
    participants: [{ fp: PEER, nickname: 'Fepo' }],
  })
  const person = tiles.find((t) => t.fp === PEER)!
  assert.equal(person.hasEffectsAudio, true)
  assert.equal(person.effectsAudioStream, undefined)
  assert.equal(person.effectsAudioKey, `fx:${PEER}`)
})

test('camera desligada não tira o audio do peer', () => {
  const stream = fakeStream({ video: true, live: false })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, stream, cameraOn: false }],
  })
  const peer = tiles.find((t) => t.fp === PEER)!
  assert.equal(peer.stream, undefined)
  assert.equal(peer.audioStream, stream)
})

test('meu próprio quadrado não pede áudio remoto', () => {
  const mine = fakeStream()
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: ME }],
    local: { stream: mine, cameraOn: true },
  })
  const eu = tiles.find((t) => t.isLocal)!
  assert.equal(eu.audioStream, undefined, 'áudio local não pode ecoar')
})

test('câmera local aparece no MEU quadrado sem depender do roster', () => {
  const cam = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: ME, nickname: 'Eu' }],
    myFp: ME,
    local: { stream: cam, cameraOn: true },
  })
  const mine = tiles.find((t) => t.kind === 'participant' && t.fp === ME)!
  assert.equal(mine.isLocal, true)
  assert.equal(mine.stream, cam, 'a prévia local precisa usar o stream PRÓPRIO')
  assert.equal(mine.cameraOn, true)
  assert.equal(mine.localPreviewUnavailable, false)
})

test('desligar a câmera restaura o avatar (sem vídeo congelado)', () => {
  const tiles = buildCallTiles({
    participants: [{ fp: ME, nickname: 'Eu' }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const mine = tiles.find((t) => t.kind === 'participant')!
  assert.equal(mine.cameraOn, false)
  assert.equal(mine.stream, undefined, 'sem câmera ligada não deve haver <video>')
})

test('tela tem quadrado PRÓPRIO e a pessoa continua no dela (câmera + tela juntas)', () => {
  const cam = fakeStream()
  const screen = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: ME, nickname: 'Eu' }],
    myFp: ME,
    local: { stream: cam, screenStream: screen, cameraOn: true, sharing: true },
  })
  const person = tiles.find((t) => t.kind === 'participant')!
  const shared = tiles.find((t) => t.kind === 'screen')!
  assert.equal(person.stream, cam, 'a câmera NÃO pode ser substituída pela tela')
  assert.equal(shared.stream, screen)
  assert.notEqual(person.id, shared.id)
  assert.equal(shared.fp, ME, 'o quadrado da tela pertence à MESMA pessoa')
  assert.equal(shared.label, 'Sua tela')
})

test('tela remota não duplica o único vídeo nos dois quadrados', () => {
  const only = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: only, sharing: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const person = tiles.find((t) => t.kind === 'participant' && t.fp === PEER)!
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(person.stream, undefined, 'o vídeo consumido pela tela sai do tile da pessoa')
  assert.equal(shared.stream, only)
  assert.equal(shared.label, 'Tela de Bob')
})

test('áudio do sistema acompanha o tile que tem a mídia (nunca os dois)', () => {
  const only = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: only, sharing: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const person = tiles.find((t) => t.kind === 'participant' && t.fp === PEER)!
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(person.audioStream, undefined, 'o tile sem mídia não segura o áudio')
  assert.equal(shared.audioStream, only, 'a tela carrega o áudio do stream único')
})

test('volume da TELA é independente da voz (chaves diferentes)', () => {
  const cam = fakeStream()
  const screen = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: cam, screenStream: screen, sharing: true, cameraOn: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const person = tiles.find((t) => t.kind === 'participant' && t.fp === PEER)!
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(person.audioKey, `p:${PEER}`)
  assert.equal(shared.audioKey, `s:${PEER}`)
  assert.notEqual(person.audioKey, shared.audioKey, 'cada transmissão tem seu próprio controle')
})

test('com stream único, o áudio fica no card da TELA e a pessoa não finge tê-lo', () => {
  const only = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: only, sharing: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const person = tiles.find((t) => t.kind === 'participant' && t.fp === PEER)!
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(shared.audioKey, `s:${PEER}`)
  assert.equal(shared.hasAudio, true, 'o card que carrega o som tem o controle')
  assert.equal(
    person.hasAudio,
    false,
    'sem áudio próprio não há controle: antes ele mexia num elemento que não existia',
  )
})

test('com stream único, a chave do áudio acompanha o tile que toca', () => {
  const only = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: only, sharing: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(shared.audioStream, only)
  assert.equal(shared.audioKey, `s:${PEER}`)
})

test('com streams separados, a voz fica no tile da pessoa e o som do sistema na tela', () => {
  const cam = fakeStream()
  const screen = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: cam, screenStream: screen, sharing: true, cameraOn: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const person = tiles.find((t) => t.kind === 'participant' && t.fp === PEER)!
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(person.audioStream, cam, 'a voz do peer sai no tile da pessoa')
  assert.equal(
    shared.audioStream,
    screen,
    'o som do sistema vem no stream da TELA e não pode ser descartado',
  )
  assert.equal(person.audioKey, `p:${PEER}`, 'volume da voz é independente')
  assert.equal(shared.audioKey, `s:${PEER}`, 'volume da tela é independente')
})

test('câmera e tela remotos em streams separados ocupam quadrados separados', () => {
  const cam = fakeStream()
  const screen = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: cam, screenStream: screen, sharing: true, cameraOn: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: false },
  })
  const person = tiles.find((t) => t.kind === 'participant' && t.fp === PEER)!
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(person.stream, cam)
  assert.equal(shared.stream, screen)
})

test('parar a tela remove SÓ o quadrado da tela', () => {
  const cam = fakeStream()
  const withScreen = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: cam, sharing: true }],
    myFp: ME,
  })
  assert.ok(withScreen.some((t) => t.kind === 'screen'))

  const without = buildCallTiles({
    participants: [{ fp: PEER, nickname: 'Bob', stream: cam, sharing: false }],
    myFp: ME,
  })
  assert.equal(without.some((t) => t.kind === 'screen'), false, 'a tela sumiu')
  assert.equal(without.find((t) => t.fp === PEER)!.stream, cam, 'a câmera continua')
})

test('evento duplicado não cria quadrado nem áudio duplicado', () => {
  const cam = fakeStream()
  const dup: CallTileParticipantInput[] = [
    { fp: PEER, nickname: 'Bob', stream: cam },
    { fp: PEER, nickname: 'Bob', stream: cam },
  ]
  const tiles = buildCallTiles({ participants: dup, myFp: ME })
  assert.equal(tiles.filter((t) => t.fp === PEER).length, 1)
})

test('merge não apaga estado conhecido com campo ausente', () => {
  const tiles = buildCallTiles({
    participants: [
      { fp: PEER, nickname: 'Bob', sharing: true },
      { fp: PEER, nickname: 'Bob' },
    ],
    myFp: ME,
  })
  assert.equal(tiles.some((t) => t.kind === 'screen'), true)
})

test('fixar e expandir são independentes e por ID de transmissão', () => {
  const screenId = screenTileId(PEER)
  let sel = { pinnedId: null as string | null, expandedId: null as string | null }

  sel = nextTileSelection('pin', sel, screenId)
  assert.equal(sel.pinnedId, screenId)
  assert.equal(sel.expandedId, null, 'fixar NÃO expande')

  sel = nextTileSelection('expand', sel, screenId)
  assert.equal(sel.expandedId, screenId)
  assert.equal(sel.pinnedId, screenId, 'expandir NÃO desafixa')

  sel = nextTileSelection('collapse', sel, screenId)
  assert.equal(sel.expandedId, null)
  assert.equal(sel.pinnedId, screenId, 'recolher preserva a fixação')

  sel = nextTileSelection('unpin', sel, screenId)
  assert.equal(sel.pinnedId, null)
})

test('seleção morta é descartada (tela encerrada não trava o layout)', () => {
  const tiles = buildCallTiles({ participants: [{ fp: PEER, nickname: 'Bob' }], myFp: ME })
  assert.equal(resolveTileId(screenTileId(PEER), tiles), null, 'tela não existe mais')
  assert.equal(resolveTileId(participantTileId(PEER), tiles), participantTileId(PEER))
  assert.equal(resolveTileId(null, tiles), null)
})

test('sortTilesForPin põe o fixado primeiro sem perder ninguém', () => {
  const tiles = buildCallTiles({
    participants: [
      { fp: PEER, nickname: 'Bob' },
      { fp: 'cccccccccccc', nickname: 'Carol', sharing: true },
    ],
    myFp: ME,
  })
  const screenId = screenTileId('cccccccccccc')
  const sorted = sortTilesForPin(tiles, screenId)
  assert.equal(sorted[0].id, screenId)
  assert.equal(sorted.length, tiles.length)
})

test('tilesKey é estável e muda quando um stream aparece/some', () => {
  const a = buildCallTiles({ participants: [{ fp: PEER, nickname: 'Bob' }], myFp: ME })
  const b = buildCallTiles({ participants: [{ fp: PEER, nickname: 'Bob' }], myFp: ME })
  assert.equal(tilesKey(a), tilesKey(b))
  const c = buildCallTiles({ participants: [{ fp: PEER, nickname: 'Bob', sharing: true }], myFp: ME })
  assert.notEqual(tilesKey(a), tilesKey(c))
})

test('caminho nativo: câmera viva sem stream na página vira estado honesto', () => {
  const tiles = buildCallTiles({
    participants: [{ fp: ME, nickname: 'Eu' }],
    myFp: ME,
    local: { stream: null, cameraOn: true, nativeMedia: true },
  })
  const mine = tiles.find((t) => t.kind === 'participant')!
  assert.equal(mine.stream, undefined)
  assert.equal(mine.localPreviewUnavailable, true, 'a UI avisa em vez de fingir vídeo')
})

test('a câmera remota não some quando o outro está compartilhando tela', () => {
  const cam = fakeStream()
  const tiles = buildCallTiles({
    participants: [{ fp: ME, nickname: 'Eu' }, { fp: PEER, nickname: 'Bob', stream: cam, cameraOn: true }],
    myFp: ME,
    local: { stream: fakeStream(), cameraOn: true },
  })
  assert.equal(tiles.find((t) => t.fp === PEER)!.stream, cam)
})

test('streamHasLiveVideo ignora trilha encerrada', () => {
  assert.equal(streamHasLiveVideo(fakeStream({ live: true })), true)
  assert.equal(streamHasLiveVideo(fakeStream({ live: false })), false)
  assert.equal(streamHasLiveVideo(fakeStream({ video: false })), false)
  assert.equal(streamHasLiveVideo(null), false)
})

test('rótulo da tela identifica quem compartilha', () => {
  assert.equal(screenTileLabel('Bob', false), 'Tela de Bob')
  assert.equal(screenTileLabel('', false), 'Tela compartilhada')
  assert.equal(screenTileLabel('Eu', true), 'Sua tela')
})

test('tela cheia é overlay: a lista de quadrados não perde ninguém', () => {
  const tiles = buildCallTiles({
    participants: [{ fp: ME, nickname: 'Eu' }, { fp: PEER, nickname: 'Bob', stream: fakeStream() }],
    myFp: ME,
    local: { stream: fakeStream(), screenStream: fakeStream(), cameraOn: true, sharing: true },
  })
  const screenId = screenTileId(ME)
  assert.ok(tiles.some((t) => t.id === screenId), 'o quadrado da tela existe')
  assert.ok(tiles.some((t) => t.fp === PEER), 'o remoto continua na lista')
  assert.equal(tiles.length, 3, 'eu + minha tela + Bob')
})

test('sinal diz cameraOn:false mas a trilha esta viva: o video APARECE', () => {
  const stream = fakeStream({ video: true, live: true })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, nickname: "Fepo", stream, cameraOn: false }],
  })
  const peer = tiles.find((t) => t.fp === PEER)!
  assert.equal(peer.stream, stream, "a trilha viva manda mais que o booleano")
  assert.equal(peer.cameraOn, true, "o selo CÂMERA segue a trilha viva")
})

test('remoto com trilha de video encerrada nao rende <video> preto', () => {
  const morta = fakeStream({ video: true, live: false })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, stream: morta, cameraOn: true }],
  })
  const peer = tiles.find((t) => t.fp === PEER)!
  assert.equal(peer.stream, undefined, "sem trilha viva é avatar, não tela preta")
  assert.equal(peer.audioStream, morta, "o áudio continua")
})

test('stream so-de-audio do remoto nao vira quadrado preto', () => {
  const soAudio = fakeStream({ video: false })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, stream: soAudio, cameraOn: true }],
  })
  const peer = tiles.find((t) => t.fp === PEER)!
  assert.equal(peer.stream, undefined, "primeiro ontrack costuma ser áudio")
  assert.equal(peer.audioStream, soAudio)
})

test('desativar vídeo esconde imagem mas mantém voz, tela e efeitos tocando', () => {
  const cam = fakeStream()
  const screen = fakeStream()
  const effects = fakeStream({ video: false })
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{
      fp: PEER, nickname: 'Bob', stream: cam, screenStream: screen, fxStream: effects,
      sharing: true, cameraOn: true,
    }],
    view: { [PEER]: { videoOff: true } },
  })
  const person = tiles.find((t) => t.kind === 'participant' && t.fp === PEER)!
  const shared = tiles.find((t) => t.kind === 'screen' && t.fp === PEER)!
  assert.equal(person.stream, undefined, 'sem <video> no card da pessoa')
  assert.equal(person.videoHidden, true)
  assert.equal(person.cameraOn, false, 'o selo de câmera não aparece por engano')
  assert.equal(person.audioStream, cam, 'o microfone continua — só o vídeo é local')
  assert.equal(person.effectsAudioStream, effects)
  assert.equal(person.audioKey, `p:${PEER}`)
  assert.equal(shared.stream, undefined, 'a tela também some')
  assert.equal(shared.videoHidden, true)
  assert.equal(shared.audioStream, screen, 'o som do sistema continua no card')
  assert.equal(shared.audioKey, `s:${PEER}`)
})

test('preferência de vídeo oculto vale só para o fingerprint escolhido', () => {
  const cam = fakeStream()
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: PEER, nickname: 'Bob', stream: cam, cameraOn: true }],
    view: { 'outro-fp': { videoOff: true } },
  })
  const peer = tiles.find((t) => t.fp === PEER)!
  assert.equal(peer.stream, cam)
  assert.equal(peer.videoHidden, false)
})

test('não dá para esconder o próprio vídeo pelo menu (só remotos)', () => {
  const cam = fakeStream()
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{ fp: ME, nickname: 'Eu' }],
    local: { stream: cam, cameraOn: true },
    view: { [ME]: { videoOff: true } },
  })
  const mine = tiles.find((t) => t.isLocal)!
  assert.equal(mine.stream, cam)
  assert.equal(mine.videoHidden, false)
})

test('vídeo remoto por URL (nativo) também some ao desativar', () => {
  const tiles = buildCallTiles({
    myFp: ME,
    participants: [{
      fp: PEER, nickname: 'Bob', videoUrl: 'blob:camera', screenVideoUrl: 'blob:tela',
      sharing: true,
    }],
    view: { [PEER]: { videoOff: true } },
  })
  assert.equal(tiles.find((t) => t.kind === 'participant')!.videoUrl, undefined)
  assert.equal(tiles.find((t) => t.kind === 'screen')!.videoUrl, undefined)
})
