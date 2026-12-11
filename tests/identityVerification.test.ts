import test from 'node:test'
import assert from 'node:assert/strict'
import {
  clearIdentityVerification,
  identityVerificationState,
  markIdentityVerified,
  type IdentityStorage,
} from '../src/services/identityVerification.ts'

function storage(): IdentityStorage & { values: Map<string, string> } {
  const values = new Map<string, string>()
  return {
    values,
    getItem: key => values.get(key) ?? null,
    setItem: (key, value) => { values.set(key, value) },
  }
}

test('safety number igual mantém verificação; código novo exige revisão', () => {
  const store = storage()
  assert.equal(identityVerificationState('friend', 'code-123456', 'me', store), 'unverified')
  assert.equal(markIdentityVerified('friend', 'code-123456', 'me', store, 123), true)
  assert.equal(identityVerificationState('friend', 'code-123456', 'me', store), 'verified')
  assert.equal(identityVerificationState('friend', 'code-999999', 'me', store), 'changed')
  assert.equal(identityVerificationState('other', 'code-123456', 'me', store), 'unverified')
})

test('verificação não vaza para outra identidade local', () => {
  const store = storage()
  markIdentityVerified('friend', 'code-123456', 'me', store)
  assert.equal(identityVerificationState('friend', 'code-123456', 'other-account', store), 'unverified')
  assert.equal(identityVerificationState('friend', 'code-123456', 'me', store), 'verified')
})

test('remover ou corromper dados não preserva confiança', () => {
  const store = storage()
  markIdentityVerified('friend', 'code-123456', 'me', store)
  clearIdentityVerification('friend', 'me', store)
  assert.equal(identityVerificationState('friend', 'code-123456', 'me', store), 'unverified')
  markIdentityVerified('friend', 'code-123456', 'me', store)
  store.values.set('distorrent:identity-verification:v1', '{lixo')
  assert.equal(identityVerificationState('friend', 'code-123456', 'me', store), 'unverified')
})

test('entrada inválida nunca é marcada como verificada', () => {
  const store = storage()
  assert.equal(markIdentityVerified('', 'code-123456', 'me', store), false)
  assert.equal(markIdentityVerified('friend', 'x', 'me', store), false)
  assert.equal(markIdentityVerified('friend', 'code-123456', '', store), false)
  assert.equal(identityVerificationState('friend', 'x', 'me', store), 'unverified')
})
