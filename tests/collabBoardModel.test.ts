import test from 'node:test'
import assert from 'node:assert/strict'

import {
  COLLAB_BOARD_H,
  COLLAB_BOARD_W,
  COLLAB_MAX_STROKE_CHARS,
  clampBoardPoint,
  decodeStroke,
  encodeStroke,
  notePosition,
  strokeBounds,
} from '../src/services/collabBoardModel.ts'

test('traço faz round-trip e preserva a ordem dos pontos', () => {
  const pontos = [
    { x: 10, y: 20 },
    { x: 30, y: 40 },
    { x: 50, y: 60 },
  ]
  assert.deepEqual(decodeStroke(encodeStroke(pontos)), pontos)
})

test('traço descarta pontos inválidos, repetidos e fora do quadro', () => {
  const data = encodeStroke([
    { x: -10, y: 20 },
    { x: 30, y: 9999 },
    { x: 30, y: 9999 },
    { x: 40, y: 50 },
  ])
  assert.deepEqual(decodeStroke(data), [
    { x: 0, y: 20 },
    { x: 30, y: COLLAB_BOARD_H },
    { x: 40, y: 50 },
  ])
})

test('traço fica abaixo do limite de conteúdo da operação', () => {
  const pontos = Array.from({ length: 500 }, (_, i) => ({ x: i, y: i }))
  const data = encodeStroke(pontos)
  assert.ok(data.length <= COLLAB_MAX_STROKE_CHARS)
  assert.ok(decodeStroke(data).length <= 80)
})

test('decodificação é tolerante a lixo e não lança', () => {
  assert.deepEqual(decodeStroke(''), [])
  assert.deepEqual(decodeStroke('não é json'), [])
  assert.deepEqual(decodeStroke('{"x":1}'), [])
  assert.deepEqual(decodeStroke('[["a",1]]'), [])
  assert.deepEqual(decodeStroke('[["1",2]]'), [])
})

test('bounding box cobre o traço e nunca tem tamanho zero', () => {
  const b = strokeBounds([
    { x: 10, y: 20 },
    { x: 40, y: 80 },
    { x: 25, y: 50 },
  ])
  assert.deepEqual(b, { x: 10, y: 20, w: 30, h: 60 })
  assert.deepEqual(strokeBounds([]), { x: 0, y: 0, w: 1, h: 1 })
  assert.deepEqual(strokeBounds([{ x: 5, y: 6 }]), { x: 5, y: 6, w: 1, h: 1 })
})

test('clamp mantém o ponto dentro do quadro', () => {
  assert.deepEqual(clampBoardPoint(-1, -1), { x: 0, y: 0 })
  assert.deepEqual(clampBoardPoint(9999, 9999), { x: COLLAB_BOARD_W, y: COLLAB_BOARD_H })
  assert.deepEqual(clampBoardPoint(10.6, 20.4), { x: 11, y: 20 })
})

test('posição de notas novas não sai do quadro nas primeiras linhas', () => {
  for (let i = 0; i < 9; i++) {
    const p = notePosition(i)
    assert.ok(p.x >= 0 && p.x <= COLLAB_BOARD_W)
    assert.ok(p.y >= 0 && p.y <= COLLAB_BOARD_H)
  }
})
