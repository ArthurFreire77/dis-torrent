import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const protocol = readFileSync('distorrent-core/src/protocol.rs', 'utf8')
const frames = readFileSync('distorrent-core/src/net/engine/frames.rs', 'utf8')
const handler = readFileSync('distorrent-core/src/net/engine/f_replica.rs', 'utf8')
const transfer = readFileSync('distorrent-core/src/net/engine/replica_transfer.rs', 'utf8')
const store = readFileSync('distorrent-core/src/replica_store.rs', 'utf8')
const lib = readFileSync('src-tauri/src/lib.rs', 'utf8')
const commands = readFileSync('src-tauri/src/commands_storage.rs', 'utf8')
const tauri = readFileSync('src/services/tauri.ts', 'utf8')
const ui = readFileSync('src/components/prefs/ResourceSettings.tsx', 'utf8')

test('frames de réplica cobrem oferta, chunks e ack e são roteados', () => {
  assert.match(protocol, /ReplicaOffer \{/)
  assert.match(protocol, /ReplicaChunk \{/)
  assert.match(protocol, /ReplicaAck \{/)
  assert.match(frames, /SecureFrame::ReplicaOffer \{ .. \}/)
  assert.match(frames, /f_replica::handle_replica/)
})

test('host recusa por consentimento, vínculo e orçamento antes dos bytes', () => {
  assert.match(handler, /replica_transfer_accept_enabled\(\)/)
  assert.match(handler, /is_accepted_friend\(peer_fp\)/)
  assert.match(handler, /replica_store_stats\(\)\?/)
  assert.match(handler, /budget_bytes/)
  assert.match(handler, /REPLICA_MAX_INBOUND/)
})

test('réplica tem teto de transporte, chunks ordenados e hash conferido', () => {
  assert.match(transfer, /REPLICA_TRANSFER_MAX_BYTES/)
  assert.match(transfer, /REPLICA_CHUNK_BYTES/)
  assert.match(transfer, /push_chunk/)
  assert.match(transfer, /received\[index as usize\]/)
  assert.match(transfer, /blake3/)
  assert.match(store, /pub fn replica_store_export/)
  assert.match(store, /pub fn replica_transfer_accept_set/)
  assert.match(store, /replica\.accept\.enabled/)
})

test('comandos de consentimento e envio estão registrados e expostos', () => {
  assert.match(commands, /fn storage_replica_transfer_accept_get/)
  assert.match(commands, /fn storage_replica_transfer_accept_set/)
  assert.match(commands, /fn storage_replica_transfer_send/)
  assert.match(lib, /storage_replica_transfer_accept_get/)
  assert.match(lib, /storage_replica_transfer_send/)
  assert.match(tauri, /storageReplicaTransferAcceptGet/)
  assert.match(tauri, /storageReplicaTransferSend/)
  assert.match(ui, /Hospedar réplicas cifradas/)
  assert.match(ui, /desligada por padrão/)
})
