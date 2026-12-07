import test from 'node:test'
import assert from 'node:assert/strict'

import { callEventTargetsMe } from '../src/services/callSignalRouting.ts'

const EU = 'aaaaaaaaaaaa'
const OUTRO = 'bbbbbbbbbbbb'

test('sinal sem destino continua valendo (compatível com eventos antigos)', () => {
  assert.equal(callEventTargetsMe({}, EU), true)
  assert.equal(callEventTargetsMe({ target_fp: '' }, EU), true)
  assert.equal(callEventTargetsMe({ target_fp: '   ' }, EU), true)
})

test('sinal endereçado só chega ao destinatário', () => {
  assert.equal(callEventTargetsMe({ target_fp: EU }, EU), true)
  assert.equal(callEventTargetsMe({ target_fp: OUTRO }, EU), false)
  assert.equal(callEventTargetsMe({ target_fp: OUTRO }, ''), false)
})

test('destino não-string não vira passe livre nem bloqueio falso', () => {
  assert.equal(callEventTargetsMe({ target_fp: 42 }, EU), true)
  assert.equal(callEventTargetsMe({ target_fp: null }, EU), true)
})
