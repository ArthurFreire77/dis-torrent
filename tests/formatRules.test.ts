import assert from 'node:assert/strict'
import { describe, test } from 'node:test'
import { applyFormat } from '../src/shared/formatRules.ts'

describe('barra de formatação: aplica no texto', () => {
  test('sem seleção insere os marcadores e deixa o caret no meio', () => {
    const r = applyFormat('abc', 1, 1, 'bold')
    assert.equal(r.text, 'a****bc')
    assert.equal(r.caret, 3)
  })

  test('com seleção envolve o trecho e mantém o caret depois', () => {
    const r = applyFormat('abc', 1, 2, 'bold')
    assert.equal(r.text, 'a**b**c')
    assert.equal(r.caret, 6)
  })

  test('aplica itálico, sublinhado, tachado, código e spoiler', () => {
    assert.equal(applyFormat('xy', 0, 2, 'italic').text, '*xy*')
    assert.equal(applyFormat('xy', 0, 2, 'under').text, '__xy__')
    assert.equal(applyFormat('xy', 0, 2, 'strike').text, '~~xy~~')
    assert.equal(applyFormat('xy', 0, 2, 'code').text, '`xy`')
    assert.equal(applyFormat('xy', 0, 2, 'spoiler').text, '||xy||')
  })

  test('apertar de novo remove a formatação em volta', () => {
    const r = applyFormat('a**b**c', 3, 4, 'bold')
    assert.equal(r.text, 'abc')
    assert.equal(r.caret, 1)
  })

  test('cotação entra no começo da linha e sai ao repetir', () => {
    const add = applyFormat('a\nb', 2, 3, 'quote')
    assert.equal(add.text, 'a\n> b')
    assert.equal(add.caret, 5)
    const remove = applyFormat(add.text, add.caret, add.caret, 'quote')
    assert.equal(remove.text, 'a\nb')
    assert.equal(remove.caret, 3)
  })

  test('índices fora do texto são limitados sem quebrar', () => {
    const r = applyFormat('abc', 99, 120, 'bold')
    assert.equal(r.text, 'abc****')
    assert.equal(r.caret, 5)
  })
})
