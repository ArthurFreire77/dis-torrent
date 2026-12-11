import assert from 'node:assert/strict'
import { describe, test } from 'node:test'
import {
  expectedSoundShareChunkSize,
  parseSoundShareOffer,
  SOUND_SHARE_CHUNK_BYTES,
  soundShareChunkCount,
} from '../src/services/soundShareRules.ts'
import { SOUND_MAX_BYTES } from '../src/services/soundboardRules.ts'

function offer(patch: Record<string, unknown> = {}) {
  return {
    call_id: 'call-1',
    transfer_id: 'transfer-1234',
    name: 'Buzina',
    ext: 'mp3',
    size: SOUND_SHARE_CHUNK_BYTES + 100,
    seconds: 2,
    hash: 'a'.repeat(64),
    chunks: 2,
    ...patch,
  }
}

describe('sound share: contrato da oferta', () => {
  test('aceita metadados íntegros e normaliza o hash', () => {
    const parsed = parseSoundShareOffer(offer({ hash: 'A'.repeat(64) }))
    assert.equal(parsed?.hash, 'a'.repeat(64))
    assert.equal(parsed?.chunks, 2)
  })

  test('recusa tamanho, duração, extensão, hash e contagem inválidos', () => {
    for (const invalid of [
      offer({ size: 0 }),
      offer({ size: SOUND_MAX_BYTES + 1 }),
      offer({ seconds: 11 }),
      offer({ ext: 'exe' }),
      offer({ hash: 'abc' }),
      offer({ chunks: 1 }),
      offer({ transfer_id: '../../x' }),
    ]) assert.equal(parseSoundShareOffer(invalid), null)
  })
})

describe('sound share: blocos limitados', () => {
  test('calcula o tamanho exato inclusive do último bloco', () => {
    assert.equal(soundShareChunkCount(SOUND_SHARE_CHUNK_BYTES + 100), 2)
    assert.equal(expectedSoundShareChunkSize(SOUND_SHARE_CHUNK_BYTES + 100, 0), SOUND_SHARE_CHUNK_BYTES)
    assert.equal(expectedSoundShareChunkSize(SOUND_SHARE_CHUNK_BYTES + 100, 1), 100)
    assert.equal(expectedSoundShareChunkSize(SOUND_SHARE_CHUNK_BYTES + 100, 2), -1)
    assert.equal(expectedSoundShareChunkSize(SOUND_SHARE_CHUNK_BYTES + 100, -1), -1)
  })

  test('2 MB cabe em no máximo 43 blocos', () => {
    assert.equal(soundShareChunkCount(SOUND_MAX_BYTES), 43)
    assert.equal(expectedSoundShareChunkSize(SOUND_MAX_BYTES, 42), SOUND_MAX_BYTES - 42 * SOUND_SHARE_CHUNK_BYTES)
  })
})
