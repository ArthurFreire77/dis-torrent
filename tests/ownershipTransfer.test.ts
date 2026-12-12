// Transferência de dono: protocolo de duas assinaturas, autoridade no core e UI honesta.
import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const read = (path: string) => readFileSync(path, 'utf8').replace(/\r\n/g, '\n')

const protocol = read('distorrent-core/src/protocol.rs')
const ownership = read('distorrent-core/src/net/engine/ownership.rs')
const fCommunity = read('distorrent-core/src/net/engine/f_community.rs')
const community = read('distorrent-core/src/net/engine/community.rs')
const storage = read('distorrent-core/src/storage_community.rs')
const rustTests = read('distorrent-core/src/net/engine/engine_tests/ownership.rs')
const libRs = read('src-tauri/src/lib.rs')
const commands = read('src-tauri/src/commands_server.rs')
const models = read('src/services/models.ts')
const tauri = read('src/services/tauri.ts')
const browser = read('src/services/browser.ts')
const memberManager = read('src/components/server/MemberManager.tsx')
const serverSettings = read('src/components/server/ServerSettings.tsx')
const prompt = read('src/components/server/OwnerTransferPrompt.tsx')
const themeShell = read('src/designs/ThemeShell.tsx')
const mobileShell = read('src/mobile/MobileShell.tsx')

test('payload canônico tem domínio, tamanho por campo e as duas assinaturas', () => {
  assert.match(protocol, /OWNER_TRANSFER_DOMAIN/)
  assert.match(protocol, /distorrent\/community-owner-transfer\/v1/)
  const fn = protocol.slice(protocol.indexOf('pub fn owner_transfer_sign_bytes'))
  assert.match(fn.slice(0, 900), /to_be_bytes\(\)/, 'tamanho do campo antes do conteúdo')
  assert.match(fn.slice(0, 900), /at_ms\.to_be_bytes\(\)/)
  assert.match(fn.slice(0, 900), /exp_ms\.to_be_bytes\(\)/)
  assert.match(protocol, /pub struct CommunityOwnerOffer/)
  assert.match(protocol, /pub struct CommunityOwnerTransfer/)
  assert.match(protocol, /from_sig: String/)
  assert.match(protocol, /to_sig: String/)
  assert.match(protocol, /CommunityOwnerOffer\(CommunityOwnerOffer\)/)
  assert.match(protocol, /CommunityOwnerChanged \{\s*proof: CommunityOwnerTransfer/)
})

test('CommunityState carrega a prova antiga para quem estava offline', () => {
  assert.match(protocol, /owner_transfer: Option<CommunityOwnerTransfer>/)
  const i = protocol.indexOf('owner_transfer: Option<CommunityOwnerTransfer>')
  assert.match(protocol.slice(Math.max(0, i - 120), i), /serde\(default\)/, 'frame antigo não quebra')
  assert.match(community, /let owner_transfer = self\.owner_proof\(&id\);/)
  assert.match(community, /owner_transfer,/)
})

test('só o dono oferece, e o alvo precisa ser membro, não bloqueado e ter link', () => {
  const fn = ownership.slice(ownership.indexOf('pub fn community_owner_offer'))
  const trecho = fn.slice(0, 3200)
  assert.match(trecho, /self\.require_owner\(community_id\)\?/)
  assert.match(trecho, /member_role\(community_id, &to_fp\)\.is_none\(\)/)
  assert.match(trecho, /self\.is_blocked\(&to_fp\)/)
  assert.match(trecho, /self\.link_tx\(&to_fp\)\.is_none\(\)/)
  assert.match(trecho, /self\.pending_out\(community_id\)\.is_some\(\)/, 'uma oferta por vez')
  assert.match(trecho, /OFFER_TTL_MS/, 'expiração de 5 minutos')
  assert.match(trecho, /offer_payload\(&offer, &self\.identity\.fingerprint\)/)
})

test('aceitar assina o mesmo payload e só o novo dono pode anunciar a prova', () => {
  assert.match(ownership, /proof\.to_sig = self\.keypair\.sign\(&proof_payload\(&proof\)\)/)
  assert.match(ownership, /community_owner_set\(community_id, &from_fp, &self\.identity\.fingerprint\)/)
  assert.match(ownership, /ACCEPT_GRACE_MS/)
  const changed = ownership.slice(ownership.indexOf('pub(super) fn handle_owner_changed'))
  assert.match(changed.slice(0, 1400), /self\.verify_owner_transfer\(proof\)\?/)
  assert.match(changed.slice(0, 1400), /proof\.to_fp != peer_fp/)
  assert.match(changed.slice(0, 1400), /owner == proof\.from_fp/, 'só aplica sobre o dono antigo')
})

test('estado de dono diferente só entra com prova dos dois lados', () => {
  const i = fCommunity.indexOf('CommunityState {')
  const trecho = fCommunity.slice(i, i + 5000)
  assert.match(trecho, /proof\.from_fp == stored_owner/)
  assert.match(trecho, /proof\.to_fp == owner_fp/)
  assert.match(trecho, /engine\.verify_owner_transfer\(proof\)\.is_ok\(\)/)
  assert.match(trecho, /None => false/, 'sem prova mantém a recusa')
  assert.match(fCommunity, /absorb_owner_proof/)
})

test('troca de dono é transacional e condicional', () => {
  assert.match(storage, /pub fn community_owner_set/)
  const fn = storage.slice(storage.indexOf('pub fn community_owner_set'))
  assert.match(fn.slice(0, 1600), /UPDATE communities SET owner_fp=\?2 WHERE id=\?1 AND owner_fp=\?3/)
  assert.match(fn.slice(0, 1600), /if n != 1/)
  assert.match(fn.slice(0, 1600), /ON CONFLICT\(community_id,fp\) DO UPDATE SET role='owner'/)
  assert.match(fn.slice(0, 1600), /SET role='member'/)
})

test('comandos nativos existem e estão registrados', () => {
  for (const cmd of ['community_owner_offer', 'community_owner_accept', 'community_owner_decline', 'community_owner_pending']) {
    assert.match(commands, new RegExp(`pub\\(crate\\) fn ${cmd}`), `${cmd} implementado`)
    assert.match(libRs, new RegExp(`commands_server::${cmd}`), `${cmd} registrado`)
  }
})

test('contrato de serviços: nativo chama o core; navegador não finge autoridade', () => {
  for (const m of ['communityOwnerOffer', 'communityOwnerAccept', 'communityOwnerDecline', 'communityOwnerPending']) {
    assert.match(models, new RegExp(`${m}\\(`), `${m} no contrato`)
    assert.match(tauri, new RegExp(`${m}:`), `${m} no Tauri`)
  }
  assert.match(tauri, /invoke<void>\('community_owner_offer'/)
  assert.match(tauri, /invoke<void>\('community_owner_accept'/)
  assert.match(browser, /communityOwnerOffer:[\s\S]{0,200}só existe no app nativo/)
  const browserTransfer = browser.slice(
    browser.indexOf('communityOwnerOffer:'),
    browser.indexOf('communityOwnerPending:') + 200,
  )
  assert.doesNotMatch(browserTransfer, /writeJson|owner_fp\s*:|communityFullSync/, 'não troca dono local')
})

test('dono vê a ação com confirmação explícita; quem não é dono não vê', () => {
  assert.match(memberManager, /onTransferOwner\?: \(fp: string\) => Promise<void>/)
  assert.match(memberManager, /onTransferOwner && fp !== ownerFp && !souEu/)
  assert.match(memberManager, /Transferir propriedade/)
  assert.match(memberManager, /disabled=\{!confirmou\}/, 'exige confirmação')
  assert.match(memberManager, /deixa de\s*ser dono/)
  assert.match(memberManager, /perco os\s+poderes de dono/)
  assert.match(serverSettings, /ehDono \? props\.onMemberTransferOwner : undefined/)
  assert.match(themeShell, /onMemberTransferOwner=\{services\.kind === 'native'/)
})

test('oferta recebida aparece nos dois shells e o aceite atualiza a lista', () => {
  for (const shell of [themeShell, mobileShell]) {
    assert.match(shell, /<OwnerTransferPrompt/)
    assert.match(shell, /community_owner_offer/)
    assert.match(shell, /community_owner_changed/)
    assert.match(shell, /communityOwnerAccept/)
  }
  assert.match(prompt, /Aceitar e virar dono/)
  assert.match(prompt, /Recusar/)
  assert.match(prompt, /onAccept/)
  assert.match(prompt, /expira/)
})

test('testes Rust cobrem não-dono, prova forjada, expiração, offline e replay', () => {
  for (const nome of [
    'nao_dono_nao_transfere_propriedade',
    'oferta_recusa_alvo_fora_e_bloqueado',
    'oferta_aceite_trocam_dono_dos_dois_lados',
    'prova_forjada_nao_troca_dono',
    'oferta_expirada_e_segunda_oferta_sao_recusadas',
    'membro_offline_aceita_estado_com_prova_e_recusa_sem_prova',
    'replay_da_prova_nao_corrompe_estado',
  ]) {
    assert.match(rustTests, new RegExp(`async fn ${nome}|fn ${nome}`), `${nome} existe`)
  }
})
