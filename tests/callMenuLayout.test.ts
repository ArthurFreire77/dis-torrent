import test from 'node:test'
import assert from 'node:assert/strict'
import {
  CALL_MENU_ESTIMATED_HEIGHT,
  CALL_MENU_WIDTH,
  clampCallMenuPosition,
} from '../src/services/callMenuLayout.ts'

test('clique no meio abre o menu exatamente onde o cursor está', () => {
  assert.deepEqual(
    clampCallMenuPosition({ x: 300, y: 200 }, { viewportWidth: 1200, viewportHeight: 900 }),
    { left: 300, top: 200 },
  )
})

test('perto da borda direita o menu recua para dentro da janela', () => {
  const pos = clampCallMenuPosition(
    { x: 1190, y: 100 },
    { viewportWidth: 1200, viewportHeight: 900 },
  )
  assert.equal(pos.left, 1200 - CALL_MENU_WIDTH - 8)
})

test('perto da borda inferior o menu sobe para caber inteiro', () => {
  const pos = clampCallMenuPosition(
    { x: 100, y: 880 },
    { viewportWidth: 1200, viewportHeight: 900 },
  )
  assert.equal(pos.top, 900 - CALL_MENU_ESTIMATED_HEIGHT - 8)
})

test('coordenada negativa vira a margem, nunca sai da tela', () => {
  assert.deepEqual(
    clampCallMenuPosition({ x: -50, y: -10 }, { viewportWidth: 900, viewportHeight: 700 }),
    { left: 8, top: 8 },
  )
})

test('coordenada inválida cai na margem em vez de NaN no style', () => {
  assert.deepEqual(
    clampCallMenuPosition({ x: Number.NaN, y: Number.POSITIVE_INFINITY }, { viewportWidth: 900, viewportHeight: 700 }),
    { left: 8, top: 8 },
  )
})

test('viewport menor que o menu não gera posição negativa', () => {
  assert.deepEqual(
    clampCallMenuPosition(
      { x: 10, y: 10 },
      { width: 400, height: 500, viewportWidth: 320, viewportHeight: 300 },
    ),
    { left: 8, top: 8 },
  )
})

test('margem customizada é respeitada', () => {
  assert.deepEqual(
    clampCallMenuPosition({ x: 0, y: 0 }, { viewportWidth: 800, viewportHeight: 600, margin: 20 }),
    { left: 20, top: 20 },
  )
})
