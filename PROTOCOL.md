# Protocolo

Este documento descreve o que está implementado no fio e no storage. Onde algo
não existe, o texto diz isso; não há “API futura” aqui.

## 1. Transporte

- **Frames TCP:** `u32 BE len + bytes`, teto de **1 MiB** por frame.
- **Discovery LAN:** UDP broadcast no endereço de cada interface e multicast em
  `239.255.42.99:45900`, a cada 2 s, com
  `Announcement{proto:"distorrent/v1", fp, pubkey_hex, nickname, tcp_port, ts}`.
  O receptor valida `fp == blake3(pubkey)[..12hex]`.
- **Handshake** (A = iniciador, B = respondente):

  1. `A→B Hello{fp, pub, nick, na[16], ephA[32], port}`
  2. `B→A HelloAck{fp, pub, nick, nb[16], ephB[32], sig_B = sign(transcript)}`
  3. `A→B HelloOk{sig_A = sign(transcript)}`

  `transcript = blake3("distorrent/v1|hs|" fpA|ephA|na| fpB|ephB|nb)`.

  Verificações: fingerprint ligado à pubkey e assinatura ed25519 sobre o
  transcript. Isso dá anti-MITM e anti-replay, porque os nonces são frescos.
- **Sessão:**
  `key = HKDF-SHA256(ikm = X25519(ephA, ephB), salt = na||nb,
  info = "distorrent/v1/session-chacha20poly1305")`.
  Frames AEAD usam nonce de 12 bytes `dir(1) || counter(8 BE) || zeros(3)`,
  `dir` 0 = iniciador e 1 = respondente, AAD = `"distorrent/frame"`.
- **Heartbeat:** Ping a cada 10 s. Silêncio acima de 25 s marca o peer
  `OFFLINE`; a reconexão usa backoff exponencial de 1 s a 15 s.

## 2. Frames de sessão

`SecureFrame` é um enum cifrado. Os frames de conversa são:

```
Msg(MessageEnvelope) | ChannelMsg | Ack{msg_id} | Ping{ts} | Pong{ts} | Bye
```

O enum completo inclui arquivos, chamadas, comunidades, presença e bots; a
fonte é `distorrent-core/src/protocol.rs`.

### 2.1 Atestação de build (proto v5)

`transport::PROTO_V = 5` é anunciado no `Hello`/`HelloAck` e entra no `build_id`.
A camada de atestação exige `ATTEST_PROTO_V = 5` e usa quatro frames de baixo
volume:

| Frame | Campos | Papel |
|---|---|---|
| `BuildChallenge` | `nonce_hex`, `transcript_hash`, `policy` | pergunta de atestação |
| `BuildAttestResponse` | `attestation_hex` | resposta com `BuildAttestation` em hex |
| `BuildManifestPush` | `manifest_hex` | manifesto assinado oferecido por um peer |
| `UpdateHint` | `version`, `manifest_hash` | aviso de atualização |

Sequência:

```
A ── BuildChallenge{nonce32, blake3(transcript), policy} ──▶ B
A ◀─ BuildAttestResponse{attestation_hex} ───────────────── B
```

- O desafio é enviado quando o peer fica online e **só** se `proto_v >= 5`.
  Peer antigo não é desafiado e permanece `NAO_VERIFICADO`.
- `transcript_hash` é o hash do handshake daquela conexão. O receptor confere
  contra o próprio valor antes de responder; um peer não desafia em nome de
  outra sessão.
- O nonce é guardado por peer e consumido na resposta. Uma segunda resposta
  exige novo desafio.

Binding da resposta:

```
payload = BLAKE3(
  "distorrent/v1|build-attestation|"
  || transcript_hash (ASCII hex)
  || nonce (32 bytes)
  || u32 BE len(fp) || fp
  || claim canônica
)
sig = Ed25519(identidade do peer)
```

A `claim` tem ordem fixa: `version`, `manifest_hash`, `build_id`, `commit`,
`channel`, `self_integrity`, `hardware.mechanism`, `protocol_version` (u32) e
`security_epoch` (u64). Todos os campos de texto usam prefixo u32 BE de
comprimento + UTF-8.

O receptor verifica, nesta ordem: nonce esperado → transcript da sessão →
assinatura do peer autenticado → manifesto decodificado na forma canônica →
`verify_manifest` com as chaves **locais** → campos da claim iguais aos do
manifesto. `DIVERGE` declarado derruba o estado. `hardware.proof_available` é
recalculado localmente, nunca lido da claim.

Quando o veredito e a política resultam em bloqueio, o peer entra em
**quarentena**: o laço de leitura descarta todo frame que não seja `Ping`,
`Pong`, `Bye`, `BuildChallenge`, `BuildAttestResponse`, `BuildManifestPush` ou
`UpdateHint`. A sessão continua viva para o peer descobrir que precisa
atualizar.

**Compatibilidade:** peer `proto_v < 5` não é desafiado e fica
`NAO_VERIFICADO`; receptor sem chaves de confiança também não bloqueia por
`NAO_VERIFICADO` (falta de configuração não vira negação de serviço).

**Limites:** 10 desafios/10 s por peer (burst 6), 4 pushes/10 s (burst 2),
3 falhas/10 s (burst 2), 16 verificações simultâneas e teto de 256 KiB de hex
na resposta. Esgotado o orçamento de falhas, as respostas são descartadas antes
da criptografia. Spec completa em
[`docs/RELEASE_TRUST.md`](docs/RELEASE_TRUST.md).

## 3. Envelope de mensagem e IDs

```
{ id, conv_id, author_fp, body, ts, sig }
id  = blake3(author_fp|conv_id|ts|body|rand)[hex]
sig = ed25519.sign(blake3("distorrent/v1|msg|" id|conv_id|author_fp|body|ts_be))
```

O receptor valida **sempre**: `author_fp == peer da conexão`, assinatura com a
pubkey do PeerBook e `conv_id == DM determinística do par`.

- **DM id** =
  `blake3("distorrent/v1|dm|" min(fp1,fp2) "|" max(fp1,fp2))[..24hex]`.
  Os dois lados derivam o mesmo id sem coordenação.
- **Fingerprint** = `blake3(pubkey)[..12]` em hex.

## 4. Estados e outbox

- Conexão por peer e agregada:
  `DISCONNECTED | CONNECTING | CONNECTED | RECONNECTING`.
- Mensagem de saída: `pending → sending → sent → delivered` (ou `failed`);
  de entrada: `ok`.
- Mensagens `pending` são reenviadas ao reconectar até o ACK. O receptor
  deduplica por `id`.
- Em grupo/canal, o status `read` só aparece quando **todos** os membros
  esperados têm recibo (`read_receipts`). O primeiro leitor não marca a
  mensagem como lida para todos. `SecureFrame::Read` registra um membro; a UI
  lê `message_receipts` e mostra quem visualizou e quando.

## 5. Storage

`distorrent-core/src/storage.rs`, SQLite em WAL. O schema atual é **v15** e é
atualizado por migrations; bancos antigos sobem automaticamente. Grupos de
tabelas:

| Grupo | Tabelas |
|---|---|
| Base | `kv`, `peers`, `conversations`, `messages`, `outbox` |
| Identidade | apelido, segredo selado, preferências da conta |
| Social | amigos, grupos, `communities`, `channels`, `community_members`, cargos, `bots` |
| Segurança | `server_rules`, `audit_log`, `reputation`, `reports` |
| Mensagens | anexos/metadados, `thread_id`, `read_receipts`, `local_hidden` |
| Arquivos | `files` com `seeded_at`, catálogo de anúncios |
| Bots | config, `bot_logs`, `bot_vars`, `warnings`, `webhook_secret` |
| Chamadas e presença | `voice_states`, `call_*`, presença com TTL |

`MessageEnvelope` é append-only e verificável fora de banda: a assinatura é do
autor e o receptor revalida sempre.

## 6. Comunidades, canais e convites

- **Comunidades** em `social.rs`: `Community{community_id, owner_fp, …}`,
  canais com categoria e posição, criação por wizard.
- **Convites** são tokens assinados pelo dono, com expiração e número de usos
  (`distorrent/v1|invite|community|member|exp`). Não há segredo permanente em
  URL.
- **Permissões** são validadas no core (`moderation.rs`), nunca na UI. Kick,
  ban, mute e shadow-ban geram entrada em `audit_log`.
- **Cargos e bots** são persistidos no servidor e sincronizados do dono para os
  membros. No modo navegador, o fallback é `localStorage`.

### 6.1 Servidor público × privado

`communities.is_public` decide quem entra:

| Valor | Quem entra | Como |
|---|---|---|
| `0` (padrão) | só quem tem convite | token assinado pelo dono |
| `1` | qualquer pessoa | `JoinCommunity` sem token |

O padrão é privado, inclusive para banco antigo e frame sem o campo
(`#[serde(default)]`). Nada abre por omissão.

O interruptor **Servidor público** aparece na criação (passo Identidade) e
depois em Configurações → Visão geral. Só o dono muda (`require_owner`), e o
novo estado vai para todos os membros na hora.

Para entrar num servidor público, o cliente chama
`joinPublicCommunity(hostFp, communityId)`: o host recebe `JoinCommunity` com
token vazio, confere `community_is_public` e responde “este servidor é privado
— peça um convite” se a regra tiver mudado. O `CommunityState` só é aceito se
vier do dono (`peer_fp == owner_fp`).

Servidor público não é porta aberta: cada peer tem 6 tentativas por 10 s
(burst 3), configuráveis por `DISTORRENT_LIMIT_JOIN_10S` e
`DISTORRENT_LIMIT_JOIN_BURST`. Estourou, a resposta é “muitas tentativas de
entrada — aguarde um pouco”.

O que **não** muda: convite continua funcionando; aprovação do dono só existe
no privado; banir/expulsar continua valendo; e marcar público **não** publica o
servidor num diretório — para entrar, a pessoa ainda precisa do fingerprint do
dono e do ID do servidor.

## 7. Amizade, contatos e mensagens iniciais

O relacionamento é local e simétrico por protocolo, sem servidor central:

- `friends.status`: `accepted`, `pending_in`, `pending_out`, `blocked`,
  `rejected`, `removed`. `blocked_at` sobrevive à remoção; desbloquear é ação
  explícita.
- **Pedido cruzado** termina `accepted` dos dois lados: o `FriendRequest` que
  chega com `pending_out` local aceita.
- **Perfil não cria amizade.** `ProfileSet` só grava o perfil; não dá permissão
  de DM nem de chamada.
- Pedido vencido (30 dias) sai das listas de pendentes.
- **Mensagens iniciais:** sem amizade aceita, até **3 por direção** numa DM. O
  contador é persistido (`dm_intro`), conferido no emissor e no receptor, e não
  zera ao apagar a conversa. Aceitar a amizade libera a conversa.
- **Autorização:** roster de grupo pertence ao criador (`group_owners`), não ao
  primeiro membro da lista. Mensagem de canal sem a chave do autor é recusada.
- **Presença** só é anunciada para contatos sociais (amigo, grupo ou servidor
  em comum) e vira `offline` quando o link cai.

## 8. Arquivos e swarm

Um arquivo enviado no chat não passa por servidor. O remetente divide o
conteúdo em blocos, anuncia os metadados e serve os blocos a quem pedir. Quem
baixa o arquivo inteiro também passa a semear.

### 8.1 Identidade do arquivo

| Campo | Origem | Observação |
|---|---|---|
| `file_id` | aleatório + timestamp no envio | único por envio, não por conteúdo |
| `name` | basename | path traversal é removido em `shareFile` |
| `size` | bytes reais | teto validado em `validateAnnounce` |
| `chunks` | `ceil(size / CHUNK)` | `CHUNK` = 256 KiB |
| `hash` | blake3 do arquivo inteiro | conferido ao final |
| `chunk_hashes` | blake3 de cada bloco | conferido por bloco; omitido acima de 4096 blocos (o frame tem teto de 1 MiB) |

O anúncio é um `FileAnnounce`: só metadados, nenhum conteúdo.

### 8.2 Envio

1. `fileSwarm.shareFile(file)` lê os bytes, calcula os hashes e mantém tudo em
   memória (`have` = todos os blocos) **até 64 MB**.
2. Acima de 64 MB, o hash é calculado em streaming (`File.slice`), cada bloco é
   lido do arquivo original no momento do pedido e o caminho é registrado em
   `seed.meta.<file_id>` para sobreviver a fechar e reabrir o app.
3. `services.fileAnnounce(...)` persiste a linha em `files` e manda o
   `FileAnnounce` para os peers online naquele instante.
4. A mensagem na conversa leva os metadados (`encodeFileBody`); quem recebe vê
   o cartão e escolhe baixar.

### 8.3 Download

1. `onAnnounce` registra o arquivo e o remetente como seeder, sem baixar nada
   sozinho. Prévia de mídia só é buscada após clique explícito.
2. `fetchSwarm` pede os blocos que faltam em paralelo adaptativo (8 por seeder,
   com teto), alternando entre seeders.
3. Cada bloco é conferido contra `chunk_hashes`; bloco inválido marca o peer e
   é pedido a outro.
4. **Até 64 MB**, os blocos ficam em memória. **Acima disso**, cada bloco vai
   para o spool em disco (`spool_put`), um `.blk` por bloco; a memória guarda só
   o bitmap (`ChunkSet`).
5. Ao completar, o Rust monta o arquivo (`spool_finish`), confere o hash inteiro
   em streaming e move para a pasta escolhida.
6. `markDownloaded` libera a RAM e o nó passa a se anunciar como seeder.

Acima de **512 MB**, o download pergunta onde salvar e mostra o espaço livre.
Cancelar não baixa nada. A pasta escolhida vale para os próximos downloads; se
sumir (pen drive removido), o app volta para Downloads.

### 8.4 Prévia e cache

| Tipo | Cache | Prévia sob clique |
|---|---|---|
| imagem | 7 MB | 7 MB |
| vídeo | 250 MB | 40 MB |
| outro | 0 | 0 |

A chave é `swarm:<file_id>:<index>`. O `DiskLru` (`core/cache.rs`) aplica TTL de
7 dias (configurável de 1 a 30) e teto de tamanho; o que expira sai primeiro e
o TTL é renovado a cada leitura.

### 8.5 Persistência da semeadura

| Mecanismo | Efeito |
|---|---|
| `seeded_at` em `files` | grava o instante do último anúncio |
| `reannounce_files()` | a cada 15 s re-anuncia até 128 arquivos, no máximo a cada 30 s por arquivo |
| `flush_files_to(peer)` | ao conectar, manda até 128 arquivos ainda não anunciados nos últimos 30 s |
| `seed.meta.<file_id>` | reabre a semeadura no boot, sem copiar o arquivo |

### 8.6 Retomada

- **Quem baixa:** o spool fica em `<app_data>/spool/<hash do file_id>/`, com o
  bitmap `.bits`. Ao reabrir, `ensureHydrated` lê o bitmap e continua do bloco
  que faltou. O download em andamento volta como `queued` e reinicia sozinho.
- **Quem semeia:** `restoreSeeds()` (`seed_list`) re-registra os caminhos salvos
  e re-anuncia; cada bloco é lido do disco no pedido.
- Spools e caminhos com mais de 7 dias são apagados (`spool_gc`), assim como
  entradas cujo arquivo sumiu.

### 8.7 O que ainda não existe

- **Replicação e IMR:** o catálogo guarda anúncios; o app não baixa nem replica
  arquivos de terceiros por conta própria. “Última cópia” significa que o app
  não apaga o arquivo local nem o spool em andamento; não há garantia de
  disponibilidade após o dono ficar offline.
- **BitTorrent real:** não há DHT de arquivos nem troca de blocos entre
  terceiros. Quem não tem o arquivo pede ao dono/seeder, não a um intermediário.
- **Limite de banda por transferência:** existe `NetLimiter` para a rede em
  geral, não por arquivo.

### 8.8 Limites e validações

- Catálogo remoto: no máximo 2.000 anúncios e 8 GiB declarados por dono;
  20.000 anúncios e 64 GiB no total. Anúncio sem renovação expira em 30 dias. A
  poda nunca toca nas linhas do próprio usuário.
- Tamanho máximo por anúncio: **500 GiB** (`MAX_ANNOUNCED_FILE_BYTES` e
  `VITE_DISTORRENT_MAX_FILE_MB`, padrão 512000). Blocos máximos: 2.200.000.
- Bloco acima de 512 KiB é recusado em `file_send_chunk`.
- Arquivo com nome executável é bloqueado no salvamento (`spool_finish` e
  `save_file_stream`) e na triagem por magic bytes.
- O hash final é conferido em streaming; o hash anunciado pode vir truncado em
  32 hex e a comparação é por prefixo.

## 9. Privacidade e limites de rede

Em `proxy` e `full` (Tor), o dial é **fail-closed**: se o SOCKS5 falha, não há
fallback direto. Inbound direto é recusado, discovery UDP/mDNS/UPnP fica
desligado na fonte e trocar o modo derruba sessões diretas vivas na hora.

Todo caminho de entrada tem rate limit em dois andares: **throttle** (excedente
descartado, sessão preservada) e **kill** (flooding encerra a sessão). Frames e
bytes são limitados independentemente. A tabela completa e o modelo de ameaça
estão em [`SECURITY.md`](SECURITY.md).
