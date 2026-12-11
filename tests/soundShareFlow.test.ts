import test from 'node:test'
import assert from 'node:assert/strict'
import { build } from 'esbuild'
import { blake3 } from '@noble/hashes/blake3.js'
import { bytesToBase64 } from '../src/shared/base64.ts'

function wav(): Uint8Array {
  const rate = 8000
  const out = new Uint8Array(44 + rate)
  const view = new DataView(out.buffer)
  out.set([0x52, 0x49, 0x46, 0x46], 0)
  out.set([0x57, 0x41, 0x56, 0x45], 8)
  view.setUint32(24, rate, true)
  view.setUint32(28, rate, true)
  return out
}

function hash(bytes: Uint8Array): string {
  return Array.from(blake3(bytes)).map(x => x.toString(16).padStart(2, '0')).join('')
}

async function loadService(key: string, myFp: string) {
  const globalKey = `__sound_share_test_${key}`
  ;(globalThis as any)[globalKey] = {
    listeners: new Set<(ev: any) => void>(),
    offers: [] as any[],
    responses: [] as any[],
    chunks: [] as any[],
    saved: [] as any[],
    bytes: wav(),
    activeCallInfo: () => ({
      callId: 'call-1', myFp,
      participantFps: ['me', 'peer'],
      participants: [{ fp: 'me' }, { fp: 'peer' }],
    }),
  }
  const state = (globalThis as any)[globalKey]
  state.subscribe = (cb: (ev: any) => void) => { state.listeners.add(cb); return () => state.listeners.delete(cb) }
  state.soundShareOffer = async (targetFp: string, offer: any) => { state.offers.push({ targetFp, offer }) }
  state.soundShareRespond = async (targetFp: string, callId: string, transferId: string, accepted: boolean) => {
    state.responses.push({ targetFp, callId, transferId, accepted })
  }
  state.soundShareChunk = async (targetFp: string, callId: string, transferId: string, index: number, dataB64: string) => {
    state.chunks.push({ targetFp, callId, transferId, index, dataB64 })
  }
  state.soundRead = async () => bytesToBase64(state.bytes)
  state.soundSave = async (meta: any, bytes: Uint8Array) => {
    state.saved.push({ meta, bytes })
    return { ...meta, id: `saved-${state.saved.length}`, created_at: 1 }
  }
  state.prepare = async (file: File) => ({
    meta: { name: file.name.replace(/\.[^.]+$/, ''), ext: 'wav', bytes: state.bytes.length, seconds: 1, source: 'teste' },
    bytes: state.bytes,
  })
  const result = await build({
    entryPoints: ['src/services/soundShare.ts'],
    bundle: true,
    write: false,
    format: 'esm',
    platform: 'node',
    target: 'node22',
    plugins: [{
      name: `sound-share-${key}`,
      setup(builder) {
        builder.onResolve({ filter: /^\.\/(index|callManager|soundboard)$/ }, (args) => {
          if (!args.importer.endsWith('soundShare.ts')) return
          return { path: args.path, namespace: `sound-share-${key}` }
        })
        builder.onLoad({ filter: /.*/, namespace: `sound-share-${key}` }, (args) => {
          const global = JSON.stringify(globalKey)
          if (args.path === './index') return { contents: `const s=globalThis[${global}]; export const services={subscribe:s.subscribe,soundShareOffer:s.soundShareOffer,soundShareRespond:s.soundShareRespond,soundShareChunk:s.soundShareChunk}`, loader: 'ts' }
          if (args.path === './callManager') return { contents: `export const callManager={activeCallInfo:()=>globalThis[${global}].activeCallInfo()}`, loader: 'ts' }
          return { contents: `const s=globalThis[${global}]; export const soundRead=s.soundRead; export const soundSave=s.soundSave; export const soundboard={prepare:s.prepare}`, loader: 'ts' }
        })
      },
    }],
  })
  const module = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString('base64')}`)
  return { api: module.soundShare, state, globalKey }
}

test('efeito só viaja após aceite; recusa não salva nem envia bytes', async (t) => {
  const sender = await loadService('sender', 'me')
  const receiver = await loadService('receiver', 'peer')
  t.after(() => {
    delete (globalThis as any)[sender.globalKey]
    delete (globalThis as any)[receiver.globalKey]
  })
  const meta = { id: 'sound-1', name: 'Bip', ext: 'wav', bytes: sender.state.bytes.length, seconds: 1, source: 'teste', created_at: 1 }
  const id = await sender.api.send(meta, 'peer')
  assert.equal(sender.state.offers.length, 1)
  assert.equal(sender.state.chunks.length, 0, 'oferta não contém bytes')

  for (const listener of receiver.state.listeners) listener({
    type: 'sound_share_offer', call_id: 'call-1', transfer_id: id,
    name: 'Bip', ext: 'wav', size: sender.state.bytes.length, seconds: 1,
    hash: hash(sender.state.bytes), chunks: 1, from_fp: 'me',
  })
  assert.equal(receiver.api.incoming()[0].status, 'pending')
  assert.equal(receiver.state.saved.length, 0)

  await receiver.api.accept(id)
  for (const listener of sender.state.listeners) listener({ type: 'sound_share_response', call_id: 'call-1', transfer_id: id, accepted: true, from_fp: 'peer' })
  await new Promise<void>(resolve => setImmediate(resolve))
  assert.equal(sender.state.chunks.length, 1, 'aceite libera os blocos')

  for (const chunk of sender.state.chunks) {
    for (const listener of receiver.state.listeners) listener({
      type: 'sound_share_chunk', call_id: chunk.callId, transfer_id: chunk.transferId,
      index: chunk.index, data_b64: chunk.dataB64, from_fp: 'me',
    })
  }
  await new Promise<void>(resolve => setImmediate(resolve))
  await new Promise<void>(resolve => setImmediate(resolve))
  assert.equal(receiver.state.saved.length, 1)
  assert.equal(receiver.api.incoming()[0].status, 'saved')

  const declinedId = 'declined-1234'
  for (const listener of receiver.state.listeners) listener({
    type: 'sound_share_offer', call_id: 'call-1', transfer_id: declinedId,
    name: 'Não aceito', ext: 'wav', size: receiver.state.bytes.length, seconds: 1,
    hash: hash(receiver.state.bytes), chunks: 1, from_fp: 'me',
  })
  await receiver.api.decline(declinedId)
  assert.equal(receiver.state.saved.length, 1)
  assert.equal(receiver.api.incoming().some((x: any) => x.offer.transfer_id === declinedId), false)
  assert.equal(receiver.state.responses.at(-1).accepted, false)
})
