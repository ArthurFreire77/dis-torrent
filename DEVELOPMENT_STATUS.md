# DisTorrent — Estado de Desenvolvimento

> Documento de continuidade. Registra o que foi verificado no código e nos testes,
> não o que a interface promete. Atualizado ao fim de cada bloco.

## Versão e linha de base

- A release `1.2.0-alpha` (tag `v1.2.0`) foi publicada, mas quebrou a abertura
  de bancos antigos: o índice `idx_files_community` era criado antes do
  `ALTER TABLE files ADD COLUMN community_id`, e a UI caía em “Criar conta”.
  Identidade e segredo no keyring nunca foram apagados.
- Correção no commit `89206fc`: índice de `files` depois do `ALTER`, teste de
  regressão com schema v15 sem `community_id`, tela de erro + retry no boot dos
  dois shells e confirmação do keyring antes de apagar o segredo do SQLite.
- `1.2.1-alpha` foi instalada nesta máquina por cima da 1.2.0; a conta existente
  abriu com a identidade `f2dbd8491229` e o banco real foi migrado sem perda.
- Correção de UI no commit `6e47046`: no painel do cofre de um aparelho que já
  tem conta, a migração só oferece o papel de aparelho antigo; o papel de
  aparelho novo continua restrito à tela de criação de conta. O teste
  `tests/migrationRole.test.ts` cobre esse encadeamento.
- Assets Windows, Linux e Android foram reconstruídos do zero a partir de
  `4c182f2` (worktree limpo) e publicados na tag `v1.2.1`: `.exe`, `.deb`,
  AppImage, APK arm64 e `distorrent-manifest.bin` assinado 2-de-3 com `PASS`.
  O `.exe` público foi baixado, conferido por SHA256, com MOTW e Defender sem
  ameaças; a release ficou Latest (`draft:false`, `prerelease:false`).
- A release `1.2.4-alpha` (tag `v1.2.4`) saiu de `58b869e` com os quatro assets
  e o manifesto assinado 2-de-3 (`PASS`); o `.exe` público foi baixado,
  conferido por SHA256, com MOTW e Defender sem ameaças, e a release ficou
  Latest. O bloco corrigiu o microfone que caía (`58b869e`) e o status de
  mensagem que regredia (`7b5e17b`).
- Gates da `1.2.4-alpha`: 1244 testes TypeScript, `cargo test --lib` 645,
  `social_layer` 77, `social_parity` 15, `call_signaling_e2e` e `vtunnel_e2e`
  aprovados. Sem validação em Android real, dois aparelhos, CGNAT, hardware de
  mídia ou auto-update ponta a ponta.
- A especificação citava `1.1.83`; essa versão não existia no código nem em tags.
- Decisão do dono (2026-12-12): o marco DI é `1.2.0-alpha`, tag limpa
  `v1.2.0`, com atualização automática. O bump e a publicação foram autorizados
  depois de todos os blocos validados.
- A release `v1.2.1` foi criada a partir do commit `4c182f2`, que era
  `origin/main` na publicação; a `v1.2.0` saiu de `019929a`.
- Commits locais relevantes:
  - `5e14b33` — privacidade de chamadas 1:1 no motor;
  - `3313def` — autorização de estado de comunidade e PEX;
  - `017eda4` — Storage Guard mínimo para anúncios de arquivo;
  - `b93bee5` — teste da poda periódica;
  - `555de0d` — registro do estado real;
  - `9832120` — cache de falha do STUN e endpoint TCP do punch;
  - `84a9b80` — evento de dono alheio, teto zero-size e desempate da poda;
  - `e57e502` — teto do catálogo de anúncios na WebView;
  - `0ab3d22` — log e documentação do DHT;
  - `40e7160` — anúncios em lotes e orçamentos por identidade;
  - `1ce37d1` — mapa de identidades cheio não devolve burst;
  - `43d5fb9` — registro do limite do mapa de identidades;
  - `abe591c` — quota por bytes e retenção de 30 dias no catálogo;
  - `bbca1cb` — anúncio público em tópico hasheado com fallback legado;
  - `ba68d05` — botão de sair do grupo no desktop e no celular;
  - `915bfdb` — soundboard entregue aos peers e mute de efeitos por pessoa;
  - `4d4a686` — migração de identidade pela LAN (protocolo e UI);
  - `2d944b0` — chaves direcionais na migração e entrada pré-login;
  - `b30a74d` — merge de `feat/identity-migration` na `main`;
  - `73a536d` — correção da corrida no teste de validade do código;
  - `e9ed97a` — transferência de propriedade com prova dos dois lados;
  - `8ce65a7` — merge de `feat/ownership-transfer` na `main`.

## Programa DI (auditoria e execução, iniciado em 2026-12-12)

- A especificação DI citava `1.1.83` na abertura do programa; ao final o código,
  as tags e a release foram para `1.2.0-alpha` / `v1.2.0`, com autorização do
  dono.
- Especificação completa preservada em `docs/DI.md`; leia antes de executar
  qualquer parte do programa. O arquivo só será removido ao final, por pedido do
  dono.
- Modelo principal da sessão: DeepSeek V4.1 Flash. Kimi K3.1 Pro existe nos
  provedores `nvidia`/`kilo`, mas não há troca de modelo da sessão em runtime;
  os executores são os subagentes DeepSeek configurados.
- Fase A concluída: versão, release, tags, `origin/main` e baseline verificados.
- Fase B em andamento: quatro auditorias somente-leitura delegadas a subagentes
  DeepSeek (rede, armazenamento, experiência/apps/chamadas e
  identidade/segurança/plataforma). Os resultados entram neste arquivo antes de
  qualquer implementação do bloco correspondente.
- Ordem inicial dos blocos, ajustável após a auditoria:
  1. fundação de armazenamento (contribuição, quotas por servidor, IMR e
     proteção da última cópia);
  2. integridade e recuperação (Data Integrity Guardian, blocos ausentes);
  3. rede (self-healing, rotas alternativas, presença);
  4. identidade (revogação de dispositivo e multi-dispositivo);
  5. experiência (Activity Stream, Community Memory, Network Map);
  6. aplicativos e chamadas adaptativas;
  7. plataforma (updates Linux/Android, rollback, CI/CD).
- Regra mantida: cada bloco só é declarado concluído com testes executados e
  registro real; push, tag e release foram autorizados pelo dono e executados
  nesta etapa.

## Blocos DI implementados (2026-12-12)

### Armazenamento, IMR, réplicas e integridade

- `storage_guard.rs`: contribuição de 1–10 GB persistida em KV, quotas global e
  por dono, reserva, uso por servidor, taxa de utilização e alocação declarada
  por servidor. A quota por servidor 7.2 passou a medir o uso real:
  `FileAnnounce.community_id` é opcional, e o anúncio remoto novo é contabilizado
  pelo `community_id` que o peer declarou.
- `storage_peers.rs`: anúncio remoto novo acima da quota por dono/global é
  negado; antes da negação o IMR tenta evicção segura. Arquivo próprio e
  renovação do mesmo `file_id` nunca são bloqueados.
- `storage_guard.rs` (IMR): pontuação configurável por idade, réplicas
  verificadas e disponibilidade observada; só evicta com ≥ 2 réplicas
  verificadas registradas e nunca remove a última cópia conhecida.
- `replica.rs`: registro de réplicas por conteúdo, disponibilidade observada,
  conteúdos escassos, réplicas corrompidas e prioridade de vulneráveis.
- `replica_store.rs` (Parte 7.5): plano de dados cifrado — envelope
  XChaCha20-Poly1305 em disco, chave de conteúdo embrulhada para o destinatário,
  hash blake3 conferido na gravação e na abertura, quota do Storage Guard,
  rewrap e revogação. A chave X25519 de réplica é derivada da identidade por
  HKDF (mesmo perfil abre em outro aparelho); o host guarda ciphertext sem
  conseguir ler. 12 testes novos.
- Transporte 7.5 (`replica_transfer.rs`, `f_replica.rs`): frames
  `ReplicaOffer`/`ReplicaChunk`/`ReplicaAck`, chunks de 64 KiB, teto de 32 MiB,
  TTL de 120 s, ack em duas fases e hash blake3 conferido antes da gravação. O
  host recusa por consentimento, vínculo de amizade, quota e limites antes de
  aceitar os bytes; o consentimento é persistido, desligado por padrão e exposto
  no painel de recursos. Comandos Tauri e wrappers TS ligados.
- `integrity.rs`: verificação blake3 de blobs/blocos, isolamento de réplica ruim,
  sugestão de outra réplica verificada, log de falhas com teto.
- `stormvault.rs`: verificação de conteúdo na listagem/abertura e detecção de
  backup idêntico por digest, sem reescrever o formato.
- Limitações: o Guardian ainda não grava `integrity_failures` no fluxo de
  download; o registro de réplicas ainda não é alimentado pelo fluxo de rede; o
  IMR é conservador (fail-safe) sem esse registro. O transporte de réplica
  existe e é testado, mas ainda não foi exercitado entre dois peers reais; o
  host não abre o conteúdo e a aceitação é desligada por padrão.

### Rede, recursos e comunidade local

- `adaptive_route.rs`: pontuação de rotas com métricas opcionais (desconhecido
  entra neutro), piso duro de privacidade e escolha entre direto, via peer,
  relay comunitário e alternativo. Integrado ao pedido de caminho em
  `privacy.rs`; RTT observado por ping/pong.
- `dial2.rs`: orçamento de reconexão (30 tentativas/10 min), espera 15–90 s,
  jitter, estado honesto em `peer_diag` e limpeza do orçamento no sucesso.
- `local_community.rs`: fila offline com dedupe por ID e reconciliador
  determinístico (timestamp, autor, payload); frames LAN no motor e relatório
  de conflitos.
- `resource_manager.rs` + `src-tauri/src/resources.rs`: níveis
  Normal/Elevated/Saturated, limites manuais persistidos, multiplicador de
  sincronização, transferências simultâneas, descoberta e pausa de fundo.
  Sensores de CPU/RAM (Windows/Linux), disco livre (Windows/Unix), bateria
  (Windows/Linux ou WebView) e estado online; sensor ausente fica `None`.
  Painel nos dois shells. A política é aplicada à descoberta/DHT e o
  `downloadManager` recebe `max_transfers`; o monitor roda a cada 20 s.
- `dht.rs`: precedência Env > Preferência > Default e `dht_set_preference`;
  PEX respeita a política de recursos.
- Relay MQTT: brokers públicos consolidados em `PUBLIC_BROKERS` na porta 8883
  com TLS (rustls + `webpki-roots`), credenciais só por URL/ambiente e dial
  direto antes do relay, com upgrade por punch. A ordem é HiveMQ, EMQX,
  Mosquitto e mqttdashboard; todos usam TLS. No modo anônimo, um proxy HTTP
  CONNECT local encaminha pelo SOCKS5 mantendo o hostname real para SNI e
  verificação do certificado.
- Limitações: sensores de CPU/RAM não existem no Android; métricas de rota
  limitadas ao observado; sem teste de partição longa.

### Identidade, dispositivos e fan-out

- `device_registry.rs`: registro de até 16 dispositivos, id estável por
  `(dono, chave)`, pareamento de uso único com segredo nunca persistido em
  claro, revogação, sessão de 90 s, export assinado do registro, presença
  agregada por dispositivo e sincronização de eventos.
- Fan-out por conta: um único upstream por conteúdo, coalescência de blocos,
  failover de seed e fila offline com cursor; teste com três dispositivos.
- `commands_devices.rs` registrado no `generate_handler!` de `src-tauri`.
- Limitações: chaves por instalação, consulta de revogação no handshake LAN,
  UI de dispositivos e wiring de rede do fan-out ainda pendentes; a corrida de
  upstream é melhor-esforço.

### Apps, chamadas e plataforma

- `bots_apps.rs`: manifesto `distorrent-app/v1`, assinatura Ed25519, permissões
  com negação por padrão, replay, limites de recurso e vínculo publisher↔app.
  Corrigidos sequestro de id por segundo publisher e renovação de cota por
  relógio rebobinado.
- `commands_apps.rs` registrado; 12 comandos Tauri. Nada executa código de app:
  é um contrato de capacidades, não sandbox de SO; distribuição P2P,
  persistência SQLite e UI de concessão são lacunas.
- Chamadas: `chooseCallTopology`/`buildCallTopologyAdvice`, painel de topologia,
  teto de 16 participantes, aviso de sobrecarga acima de 7 e bloqueio apenas
  para perda medida > 25%; `collabObjects.ts` com Lamport/LWW, permissões,
  snapshots e replay. Integração real em chamadas e teste com peers reais
  pendentes.
- Plataforma: `update_restore_previous`, rollback AppImage, manifesto
  obrigatório, gate `ci-verify-manifest.mjs` fail-closed e workflows em
  `.local-ci/`; builds Linux/Android e instalação real de update não validados.


## Arquitetura identificada

- Frontend React 18 + TypeScript/Vite em `src/`; desktop `ThemeShell`, mobile
  `MobileShell` (breakpoint 768 px).
- Core P2P em Rust `distorrent-core/`; UI Tauri 2 em `src-tauri/`.
- Rede: TCP/UDP, relé com backend MQTT, DHT `mainline`, STUN, mDNS/LAN, hole
  punching e relay entre pares.
- Persistência local: SQLite (`storage.rs`) com mensagens, social, chamadas,
  presença, cofre e KV.
- Chamadas: WebRTC na WebView (Windows/Android/macOS) e mídia nativa Rust
  (Linux, `media_voice.rs`/`media_video.rs`).
- Atualização: GitHub Releases + manifesto assinado 2-de-3, verificação no Rust
  e instalador por plataforma.
- StormVault: backup/restauração local com testes; não é o armazenamento
  distribuído.

## Concluído nesta etapa

### P0: injeção de comando ao abrir release (`updater.rs`)

- `open_release_page` concatenava a URL em `cmd /C start`, então `&`, `|` ou
  `^` na URL viravam comando do Windows. Agora a URL passa por
  `release_page_allowed` (HTTPS, host e caminho oficiais, sem query/fragmento e
  só caracteres seguros) e o Windows abre por `ShellExecuteW`, sem shell.
- `open_external` usa o mesmo helper; a duplicação de código do Windows saiu.
- Testes cobrem `&`, `?`, `%`, repositório parecido, host errado e HTTP puro.

### Regra 7.3: prévia de mídia só com clique

- O desktop e o celular baixavam prévia de imagem/vídeo sozinhos ao ver o
  anúncio, e a figurinha baixava ao montar o card. Isso violava a Parte 7.3.
- Agora o card mostra “Ver prévia” para mídia dentro do limite e só então chama
  `prepareMedia`; a figurinha mostra “Ver figurinha” e só busca depois do clique.
- O cache de 7 dias continua valendo para os bytes que o usuário pediu; a
  montagem a partir de blob já presente não faz rede.
- Limites mantidos: imagem até 7 MB e vídeo até 40 MB para prévia; acima disso
  só “Baixar”. Nada é transcodificado.

### Privacidade de chamadas 1:1 (`5e14b33`)

- O motor é a autoridade: chamada 1:1 de quem não é amizade aceita é recusada por
  padrão, mesmo com cliente alterado.
- Opção explícita “Qualquer pessoa” persistida em KV; bloqueio sempre vence.
- Convite de grupo/canal exige vínculo social real, não apenas `kind` forjado.
- Sinalização solta (`CallOffer` etc.) continua exigindo sessão/vínculo.
- UI de configuração no desktop e no celular; recusa não derruba o link.
- Testes novos cobrem padrão, liberação, bloqueado, oferta solta, grupo forjado e
  persistência.

### Escalação de privilégio em comunidade/PEX (`3313def`)

- `CommunityState` de membro é ignorado por completo: canais, cargos, bots,
  tokens, permissões e lista de membros só mudam pelo dono.
- Entrada pública em `JoinCommunity` só é aceita pelo host do servidor.
- `CommunitySyncRequest` só é respondido pelo dono; membro não distribui estado.
- `PeerExchange` só é aceito de contato social; sessão autenticada sem vínculo
  não injeta endereços.
- Texto falso de transferência de posse removido de `BotsApp.tsx`.
- Cinco testes novos em `engine_tests/part2.rs` cobrem membro, dono, entrada
  pública e PEX.

### Storage Guard de anúncios (`017eda4`, `84a9b80`, `abe591c`)

- `FileAnnounce` passou a ter orçamento por peer e teto global no `NetLimiter`
  (`DISTORRENT_LIMIT_FILE_ANNOUNCE_*`), antes de qualquer escrita.
- O mesmo `file_id` só renova `created_at` para o mesmo dono; outro peer não
  sobrescreve nome, tamanho, hash nem a linha.
- Teto de 2.000 anúncios remotos e 8 GiB declarados por dono, 20.000 anúncios e
  64 GiB no total, e expiração de 30 dias sem renovação; `my_seed_files` do
  próprio usuário nunca é podado.
- `touch_file_seeded` agora exige o dono, evitando marcar linha alheia.
- A escrita SQLite de `file:chunk_hashes:*` foi removida: ninguém no Rust lia
  esses valores; o evento já entrega os hashes ao frontend. Resíduos órfãos são
  limpos na poda.
- Índices `files(owner_fp, created_at)` e `files(created_at)` para a poda.
- `FileAnnounce` de `file_id` que pertence a outro dono não emite evento para a
  UI; antes o banco recusava a troca, mas o frontend ainda via um seeder falso.
- Anúncio de tamanho zero aceita no máximo 1 bloco, fechando a alocação de
  milhões de blocos por arquivo vazio.
- Poda ordena por `created_at DESC, rowid DESC`, então empate de milissegundo não
  descarta o anúncio mais novo; a poda por dono só roda quando passa do teto.
- A WebView agora limita o catálogo remoto a 1.000 arquivos e 16 milhões de
  blocos, despejando só anúncios passivos; download em andamento e arquivo local
  nunca são removidos.
- Testes cobrem renovação por dono, tentativa de sequestro, evento suprimido,
  flood acima do teto, zero-size, poda por dono/global, expiração, preservação do
  arquivo próprio e o teto do catálogo JS.
- `abe591c` fechou a quota por bytes declarados e a retenção de 30 dias; os testes
  de poda por dono e global rodam com o limite reduzido, sem depender do teto
  gigante de produção.

### Anúncio público em tópico hasheado (`bbca1cb`)

- O anúncio de descoberta saiu de `distorrent_a_<fp>` para
  `distorrent_a2_<blake3-16 bytes em hex>`; o fingerprint cru não vai mais no
  tópico público.
- O payload do anúncio não carrega `fp`: `announce_endpoints` extrai só `lan` e
  `addr`, e a autenticidade continua vindo do handshake depois da conexão.
- Clientes novos consultam primeiro o tópico hasheado e depois o antigo, em
  modo somente leitura, para não perder peers que ainda publicam no formato
  legado. O cliente novo não publica nada no tópico cru.
- Limite honesto: quem já conhece o fingerprint pode calcular o mesmo hash; o
  hash tira o fingerprint da vista casual, não torna o usuário invisível. O
  inbox do relay (`distorrent_r_<fp>`) continua cru por ser o endereço de
  entrega, e clientes antigos não descobrem clientes novos por este canal.

### Soundboard nas chamadas (`915bfdb`)

- WebRTC: os efeitos viajam em uma m-line de áudio própria, com
  `fxStreamId`/`fxTrackId` na sinalização. `ensureSoundboardSink()` roda antes de
  criar/responder PCs, então a m-line entra na oferta/answer inicial; `fxSignaled`
  evita renegociar a cada som e a renegociação só acontece para PC antigo que
  ainda não anunciou a trilha.
- Relay: voz e efeitos usam `MediaRecorder` e filas separados. O chunk de efeitos
  leva `track: 'fx'` e é validado no codec; o receptor aplica ganho/mute com a
  chave `fx:<fp>`, independente da voz (`p:<fp>`) e da tela (`s:<fp>`).
- O botão de efeitos aparece quando a trilha existe, mesmo antes do primeiro som
  (a track fica `muted` até os dados chegarem), e também no modo relay, onde não
  há track no DOM.
- Limite: em PC legado a m-line pode exigir uma renegociação; um som tocado
  exatamente nessa janela pode não chegar. Não houve teste de áudio com dois
  peers reais nesta etapa.

### Sair do grupo (`ba68d05`)

- Desktop: botão no cabeçalho da conversa de grupo e no menu do painel; mobile:
  botão no topo e item “Sair do grupo” no menu “⋯”.
- O dono é consultado em `services.groupOwner` antes de abrir o diálogo; o fluxo
  existente decide entre sair e apagar o grupo. Nada é removido do servidor sem
  confirmação.

### Migração de identidade (mesclada, sem teste em dois aparelhos)

- Protocolo por LAN com código de uso único, X25519 efêmero, HKDF-SHA256 e
  ChaCha20-Poly1305; comandos Tauri em `commands_migration.rs` e UI em
  `IdentityMigration.tsx`.
- HKDF expand de 64 bytes dividido por `SessionRole::{Source,Host}`: cada sentido
  tem chave própria e contadores independentes. O teste
  `directional_keys_do_not_share_nonce_or_key` sela o mesmo plaintext nos dois
  papéis e confirma ciphertexts distintos, abertura cruzada e recusa do próprio
  envio.
- Entrada “Já tenho conta em outro aparelho” no `CreateAccount` nativo, antes do
  login; o painel do cofre mantém os dois papéis. A importação grava a identidade
  e deixa o cofre bloqueado até a senha correta.
- O teste de expiração tinha uma corrida (`agora + TTL + 1ms` era reavaliado com
  outro relógio e podia virar válido); a margem passou para 60 s em `73a536d`.
- Limites: o ACK confirma “recebido e validado”, não “importado”; não há
  revogação remota e o teste real de pareamento entre dois aparelhos ainda não foi
  executado.

### Transferência de propriedade (`e9ed97a`, mesclada em `8ce65a7`)

- Oferta assinada pelo dono atual (`CommunityOwnerOffer`) vale 5 minutos e exige
  link ativo com um membro; o destinatário aceita assinando o mesmo payload
  canônico `distorrent/community-owner-transfer/v1`, com domínio, tamanho por
  campo, `community_id`, `from_fp`, `to_fp`, `nonce`, `at_ms` e `exp_ms`.
- A prova (`CommunityOwnerTransfer`) só entra com as duas assinaturas conferidas
  contra a pubkey vinculada ao fingerprint. Ela viaja no `CommunityOwnerChanged`
  e opcionalmente no `CommunityState`, então membros offline reconhecem a troca
  ao sincronizar. Oferta/aceite são persistidos em KV; só o estado de dono muda
  na mesma transação SQLite (`community_owner_set`), com `WHERE owner_fp=antigo`.
- Autorização: só o dono oferece; só membro aceita; o anúncio da troca só é
  aceito quando remetente é `to_fp`, o dono guardado é `from_fp` e as duas
  assinaturas fecham. Replay idempotente não reverte um dono mais novo; prova
  forjada, remetente errado, expiração e segunda oferta são recusados.
- UI: ação “Transferir propriedade” com confirmação explícita no member manager,
  aviso de aceite no desktop/mobile; o navegador recusa honestamente, porque não
  tem autoridade criptográfica.
- Limites: a oferta de entrada vive em memória (reinício perde o aviso); a prova
  histórica não recheca expiração de propósito, para valer offline; clientes
  antigos não entendem os frames novos, então a interop mixed-version fica
  limitada; não houve teste com dois peers reais.

### Reanúncio em lotes e orçamentos por identidade (`40e7160`)

- `reannounce_files` e `flush_files_to` deixaram de despejar a biblioteca
  inteira no canal do motor: cada ciclo envia até 128 arquivos, dos menos
  recentes, e o restante entra na rotação do tique seguinte.
- `seeded_at` só é gravado quando o envio foi de fato aceito pela fila do
  motor; com a fila fechada o arquivo continua elegível para o próximo ciclo.
- `my_seed_files_batch(owner, limit, seeded_before)` usa `LIMIT` no SQLite e
  índice `files(owner_fp, seeded_at)`, evitando carregar o catálogo completo.
- O fim de sessão não chama mais `forget_peer`: orçamentos de frames, bytes,
  anúncios, pedidos de bloco, atestação e relé passam a valer por identidade
  entre reconexões. `prune_refilled` remove só células que já voltaram ao burst.
- Testes novos cobrem rotação de lote, fila fechada, flush limitado, corte por
  `seeded_at`, ordem estável e preservação de orçamento após reconexão.
- O `MAP_CAP` do `NetLimiter` não zera mais o mapa ao encher: identidades
  desconhecidas são recusadas até a manutenção remover só células que já
  reabasteceram. Antes, um flood de identidades devolvia o burst a todos.

### Auditoria do Network Map

- Não existe tela nem payload de mapa público no repositório; o
  `ConnectionDiagnostics` é local e mostra somente fingerprint próprio,
  fingerprints abreviados e estado dos peers, sem IP.
- Exposição restante: o anúncio de descoberta já usa tópico derivado
  (`bbca1cb`), mas o inbox do relay (`distorrent_r_<fp>`) continua com o
  fingerprint cru, legível por qualquer assinante do broker. Derivar esse
  endereço exige migração compatível, porque é por ele que os peers entregam
  frames ao destinatário.

## Auditorias concluídas

Quatro auditorias somente-leitura foram executadas antes das correções. Nenhum
subagente rodou build, teste, commit ou alteração: os achados abaixo vêm de leitura
de código e estão marcados como não validados em runtime quando é o caso.

### Achados consolidados e prioridade

| Prioridade | Achado | Evidência | Estado |
|---|---|---|---|
| P0 | Injeção de comando em `open_release_page` no Windows (`cmd /C start` concatenava a URL) | `src-tauri/src/updater.rs:430` | **Corrigido nesta etapa**: allowlist de página e `ShellExecuteW`, com teste |
| P0 | Relay MQTT público em porta 1883 sem TLS, com brokers fixos | `net/relay.rs`, `net/relay_mqtt.rs` | **Corrigido nesta etapa**: quatro brokers públicos em 8883/TLS, raízes `webpki-roots`, credenciais por URL/ambiente e dial direto antes do relay |
| P0 | DHT “opt-in” na documentação, mas ligada pelo app antes de subir o motor | `src-tauri/src/lib.rs:1781,1786`, `host/src/main.rs:199` | Aberto; alinhar produto e consentimento |
| P0 | Job `core-net` do CI com `continue-on-error` e suíte que engole falha | `.github/workflows/ci.yml:79,100-114` | Aberto; gate de rede não bloqueia regressão |
| P0 (potencial) | Sem teto de participantes de chamada em mesh; autorização de frames `CallRoom` não confirmada | `callManager.ts`, `call_room.rs` | Validar antes de declarar seguro |
| P1 | `release.yml` publica assets sem exigir manifesto assinado 2-de-3 | `.github/workflows/release.yml:265-279` | Aberto; publicação manual continua correta |
| P1 | Prévia de imagem/vídeo baixa bytes sozinha, violando a regra 7.3 | `src/services/fileRules.ts:79-105`, shells | **Corrigido nesta etapa** (ver abaixo) |
| P1 | `PermissionKind::Other` liberado de forma genérica na WebView | `src-tauri/src/lib.rs` | Aberto; restringir ao caso de captura de tela |
| P1 | Sem revogação de dispositivo; segredo Android guardado em SQLite | auditoria de segurança | Aberto |
| P1 | Sem Adaptive Delivery; escolha de rota é só contagem de falhas | `engine/privacy.rs`, `engine/session.rs` | Aberto |
| P1 | Fallback de relay de chamadas desativado; diagnóstico diz “sem áudio-via-relay” | `callRelayFallback.ts`, `callIce.ts` | Estado ambíguo; alinhar código e texto |
| P1 | `PresenceEngine.since` reiniciado a cada heartbeat de 30 s | `social_profiles.rs`, `runtime.rs:590-605` | **Corrigido nesta etapa**: heartbeat preserva `since`; muda só com status/custom/emoji ou offline, com teste |
| P2 | Inbox do relay ainda usa `distorrent_r_<fp>` cru | `engine/bitdht.rs`, `runtime.rs` | Aberto; migração compatível |
| P2 | STUN público revela IP a terceiros mesmo em modo cifrado | `net/stun.rs` | Aberto; STUN configurável |
| P2 | Sem presença multi-dispositivo (`fp` único) | `social.rs` | Aberto |
| P2 | `ROADMAP.md` desatualizado em relação ao código | `ROADMAP.md:5-30` | Aberto |

### Armazenamento distribuído

- Não existe motor de replicação, quotas por servidor, IMR, Replica Intelligence
  nem proteção automática da última cópia. O catálogo de arquivos crescia sem teto
  e o KV de chunk hashes era peso morto. O Storage Guard desta etapa fechou o
  crescimento básico com teto por dono/global e retenção de 30 dias; contribuição
  de 1–10 GB, quota por servidor, IMR e evicção inteligente foram implementados
  nos blocos seguintes (7.1, 7.2, 7.7 e 8).
- Prévia de imagem/vídeo disparava download automático ao renderizar o anexo, o
  que contraria a Parte 7.3. A correção exige ação explícita do usuário e está
  coberta por teste de regra.
- O StormVault lista backups sem recalcular hash; “aparece na lista” não prova
  integridade. A verificação de conteúdo precisa ocorrer na listagem e após a
  restauração.
- O EXIF é removido depois do hash no fluxo de arquivo; isso pode tornar o hash
  armazenado diferente do byte final. O pipeline precisa decidir a ordem e cobrir
  os dois caminhos (`save_file` e `save_file_stream`).

### Rede P2P

- O relay MQTT público era ponto único de falha e não usava TLS. Nesta etapa os
  brokers públicos migraram para 8883 com TLS, há quatro entradas com fallback,
  credenciais opcionais por URL/ambiente e o dial direto vem antes do relay.
- O core só liga o DHT com `DISTORRENT_DHT=1`, mas o app define a variável antes
  de subir o motor. A documentação diz “opt-in”; o produto liga por padrão.
- O STUN cacheava falha por 60 s e o punch enviava sonda UDP para a porta TCP. As
  duas foram corrigidas nesta etapa: falha do STUN expira em 10 s, o cache é
  invalidado ao trocar de modo e o punch virou TCP-only com a porta externa
  correta.
- Self-healing existe (backoff até 15 s, ping, outbox com requeue, proxy após
  falhas), mas não há limite total de tentativas por peer nem teste de partição
  longa.
- Adaptive Delivery não existe como especificado: há failover reativo por
  contagem de falhas, sem pontuação de latência, perda, jitter ou privacidade.
- O fallback de relay das chamadas está desativado no frontend; a chamada falha
  sem caminho alternativo em NAT restritivo. O texto do diagnóstico reconhece isso,
  mas os arquivos de fallback continuam no repositório.

### Identidade, experiência, apps e chamadas

- A migração entre dispositivos está mesclada na `main`, mas ainda não foi
  validada com dois aparelhos; a transferência de propriedade de servidor está
  implementada no core desde `e9ed97a`, com prova assinada pelos dois lados, e
  também aguarda teste real. O texto de UI que prometia transferência foi
  corrigido.
- Network Map: não existe tela nem payload de mapa. O `ConnectionDiagnostics` é
  local, não mostra IP e abrevia fingerprints de terceiros. O anúncio de
  descoberta já usa tópico derivado (`bbca1cb`), mas o inbox do relay continua com
  o fingerprint cru.
- Universal Activity Stream: o core grava `audit_log` por comunidade e a API
  `auditList` existe, mas nenhuma tela a consome; não há stream global, cursor nem
  paginação. Community Memory não existe (busca, pins, bookmarks e threads não
  substituem).
- Presença: TTL de 90 s, refresh de 30 s e queda de link marca offline de
  imediato. O `since` agora só reinicia quando status/custom/emoji mudam ou na
  transição para offline (o heartbeat preserva). Status desconhecido não promove
  mais para `online`; cada aparelho publica sessão própria, visibilidade
  (`contacts`/`friends`/`nobody`) e agregado com frescor confirmado/estimado. O
  que falta é exercitar a sync de presença entre aparelhos reais da mesma conta.
- Aplicativos: o contrato de capacidades existe (manifesto assinado, hash por
  arquivo, pacote `.zip` verificado, persistência atômica, grants e limites de
  CPU/memória/rede/armazenamento), mas não há runtime isolado: nenhum código de
  app é executado. Chamadas: mesh puro, um `RTCPeerConnection` por peer, com
  teto configurável de 16 e aviso de sobrecarga; Adaptive Calls é auto-downgrade
  por perda/jitter. Objetos colaborativos existem no código, restritos ao ciclo
  da chamada e sem nascer de mensagem.
- Release/auto-update: o cliente compara o núcleo `N.N.N`, exige manifesto
  assinado 2-de-3 e trust root embutida. O fluxo manual está correto; o workflow
  de release do CI ainda não exige o manifesto.

## Validações executadas

| Data | Gate | Resultado |
|---|---|---|
| 2026-12-11 | `npm run typecheck` | passou |
| 2026-12-11 | `npm run lint` | passou |
| 2026-12-11 | `npm run test:unit` | 1012 passaram, 0 falharam |
| 2026-12-11 | `npm run build` | passou |
| 2026-12-11 | `cargo fmt --all -- --check` | passou |
| 2026-12-11 | `cargo test --lib` | 435 passaram, 0 falharam |
| 2026-12-11 | `cargo clippy --lib --tests` | sem erros; avisos preexistentes |
| 2026-12-11 | `cargo check --lib` (`src-tauri`) | passou |
| 2026-12-12 | `cargo test --lib updater::tests` (`src-tauri`) | 15 passaram, 0 falharam |
| 2026-12-12 | `cargo fmt --check` (`src-tauri`) | passou |
| 2026-12-12 | `cargo check --all-targets` (`src-tauri`) | passou; 2 avisos preexistentes |
| 2026-12-12 | `npm run typecheck` | passou |
| 2026-12-12 | `npm run lint` | passou |
| 2026-12-12 | `npm run test:unit` | 1013 passaram, 0 falharam |
| 2026-12-12 | `npm run build` | passou |
| 2026-12-12 | `cargo fmt --check` (`distorrent-core`) | passou |
| 2026-12-12 | `cargo test --test social_parity --test stormvault_portable` | 27 passaram (15 + 12), 0 falharam |
| 2026-12-12 | `cargo test --lib` (`distorrent-core`) | 477 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test storage_guard` | 18 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test device_registry` | 23 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test multi_device_presence` | 7 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test community_memory` | 12 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test apps_manifest` | 16 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test security_layer` | 13 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test migrations` | 7 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test release_vector` | 12 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`src-tauri`) | 107 passaram, 0 falharam |
| 2026-12-12 | `cargo fmt --check` (`src-tauri`) | passou após formatar os arquivos novos |
| 2026-12-12 | `npm run typecheck` | passou |
| 2026-12-12 | `npm run lint` | passou após remover `target-mig-tauri/` |
| 2026-12-12 | `cargo fmt --check` (`distorrent-core`) | passou |
| 2026-12-12 | `cargo test --lib` (`distorrent-core`) | 512 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib recovery` | 15 passaram, 0 falharam |
| 2026-12-12 | `npm run typecheck` | passou |
| 2026-12-12 | `npm run lint` | passou |
| 2026-12-12 | `npm run test:unit` | 1086 passaram, 0 falharam |
| 2026-12-12 | `npm run build` | passou |
| 2026-12-12 | `cargo fmt --check` (`src-tauri`) | passou |
| 2026-12-12 | `cargo clippy --lib` (`distorrent-core`) | sem avisos nos arquivos de recuperação |
| 2026-12-12 | `cargo test --test multi_device_presence` | 11 passaram, 0 falharam |
| 2026-12-12 | `cargo test --test device_registry` | 23 passaram, 0 falharam |
| 2026-12-12 | `cargo fmt --check` (`distorrent-core`) | passou |
| 2026-12-12 | `npm run typecheck` | passou |
| 2026-12-12 | `npm run lint` | passou |
| 2026-12-12 | `npm run test:unit` | 1090 passaram, 0 falharam |
| 2026-12-12 | `npm run build` | passou |
| 2026-12-12 | `cargo fmt --check` (`src-tauri`) | passou |
| 2026-12-12 | `node --test tests/callCollab.test.ts tests/collabObjects.test.ts tests/collabBoardModel.test.ts` | 32 passaram (11 + 14 + 7), 0 falharam |
| 2026-12-12 | `npm run typecheck` | passou após integrar objetos colaborativos ao `callManager` |
| 2026-12-12 | `npm run lint` | passou |
| 2026-12-12 | `npm run test:unit` | 1110 passaram, 0 falharam |
| 2026-12-12 | `npm run build` | passou |
| 2026-12-12 | `cargo test --test apps_manifest` (`distorrent-core`) | 20 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib appzip` (`src-tauri`) | 5 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`distorrent-core`) | 512 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`src-tauri`) | 114 passaram, 0 falharam |
| 2026-12-12 | `cargo fmt --check` (`distorrent-core`) | passou |
| 2026-12-12 | `cargo fmt --check` (`src-tauri`) | passou |
| 2026-12-12 | `npm run typecheck` | passou após a UI de apps |
| 2026-12-12 | `npm run lint` | passou |
| 2026-12-12 | `npm run test:unit` | 1114 passaram, 0 falharam |
| 2026-12-12 | `npm run build` | passou |
| 2026-12-12 | `cargo test --lib replica_store` (`distorrent-core`) | 12 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`distorrent-core`) | 526 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`src-tauri`) | 114 passaram, 0 falharam |
| 2026-12-12 | `cargo fmt --check` (`distorrent-core`) | passou |
| 2026-12-12 | `cargo test --lib resource_manager` (`distorrent-core`) | 10 passaram, 0 falharam |
| 2026-12-12 | `npm run test:unit` | 1120 passaram, 0 falharam |
| 2026-12-12 | `npm run build` | passou após o painel de recursos |
| 2026-12-12 | `cargo test --lib` (`distorrent-core`) | 528 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`src-tauri`) | 115 passaram, 0 falharam |
| 2026-12-12 | `cargo fmt --check` (`distorrent-core`) | passou |
| 2026-12-12 | `cargo fmt --check` (`src-tauri`) | passou |
| 2026-12-12 | `cargo test --lib parse_broker_url_tls_e_credenciais` | 1 passou, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`distorrent-core`) | 539 passaram, 0 falharam |
| 2026-12-12 | `cargo test --lib` (`src-tauri`) | 115 passaram, 0 falharam |
| 2026-12-12 | `npm run typecheck` | passou após transporte 7.5, retenção por servidor e limites |
| 2026-12-12 | `npm run lint` | passou |
| 2026-12-12 | `npm run test:unit` | 1126 passaram, 0 falharam |
| 2026-12-12 | `npm run build` | passou |
| 2026-12-12 | `cargo fmt --check` (`distorrent-core`) | passou |
| 2026-12-12 | `cargo fmt --check` (`src-tauri`) | passou |

Não houve teste manual com dois peers reais, validação de câmera/microfone/tela,
áudio do soundboard, transferência de propriedade entre dois clientes, pareamento da
migração em dois aparelhos, objetos colaborativos em chamada real, execução de app
em runtime isolado, build Linux/Android nem instalação de auto-update nesta etapa.

## Matriz de funcionalidades (Partes 4–22 do DI)

> Preenchida com evidência de código/teste. “Interface existe” não equivale a
> “backend implementado”. “Completa no código” não equivale a validada em
> dispositivos reais.

| Parte | Área | Estado | Evidência | Lacuna honesta |
|---|---|---|---|---|
| 4 | Identidade e migração | Completa no código; não validada em 2 aparelhos | `4d4a686`, `2d944b0`, `73a536d` + testes | pareamento real e senha do cofre |
| 4 | Registro/revogação de dispositivos | Completa no código | `device_registry.rs`, 23 + 11 testes, 14 comandos Tauri, UI de aparelhos | revogação no handshake LAN e teste real |
| 4 | Fan-out entre dispositivos da conta | Completa no código (teste de 3 dispositivos) | 1 upstream/conteúdo, failover, fila offline/cursor | wiring de rede/UI e teste real |
| 5 | Transferência de propriedade | Completa no código; sem teste em 2 peers | `e9ed97a`, `8ce65a7` + 7 testes Rust e 11 TS | teste real de oferta/aceite/offline |
| 6 | StormVault | Completa no código | hash na listagem/abertura, digest incremental, testes | restauração real e compatibilidade de versões |
| 7.1 | Contribuição 1–10 GB | Completa no código | core + 6 comandos Tauri + UI em Configurações + testes | persistência real entre reinícios |
| 7.2 | Storage Guard | Completa no código | quotas global/por dono aplicadas, reserva, taxa, `FileAnnounce.community_id` e quota por servidor medida em `files.community_id`, UI de pressão e teste `quota_por_servidor_limita_anuncios_remotos` | validação entre peers reais |
| 7.3 | Regras de download | Completa | prévia só com clique; testes | validar nos dois shells em runtime |
| 7.4 | Preservação da qualidade | Completa | hash blake3, sem transcodificação | vetor de arquivo grande real |
| 7.5 | Criptografia e transporte de réplicas | Completa no código; não validada entre dois peers | `replica_store.rs` (envelope, chave embrulhada, hash, quota, rewrap/revogação) + `replica_transfer.rs`/`f_replica.rs` (chunks 64 KiB, teto 32 MiB, TTL 120 s, ack em duas fases, consentimento desligado por padrão) + comandos Tauri/TS + UI | aceitação e recuperação entre dois peers reais |
| 7.6 | Retenção | Completa no código | 30 dias no catálogo, teto, renovação, overrides por servidor com `days = 0` = nunca apagar, UI “POR SERVIDOR” e testes | validar aplicação real em servidores distintos |
| 7.7 | IMR | Completa no código | pontuação, evicção segura, última cópia, 18 testes; Guardian grava réplica no download real | validação entre peers reais |
| 7.8 | Recuperação de mensagens antigas | Completa | plano por réplica verificada + cursor, registro de metadado e fontes online, 15 testes | histórico de texto continua local (recuperação cobre blocos de arquivo) |
| 8 | Replica Intelligence | Completa no código | `replica.rs` + registro no spool/save_file_stream + plano de recuperação | distribuição automática entre dispositivos não medida |
| 9.1 | Arquitetura P2P | Completa no código | TCP/UDP, DHT, STUN, punch, relays, TLS nos brokers e dial direto antes do relay | teste real de NAT/broker e partição longa |
| 9.2 | Pontos únicos de falha | Completa no código | 4 brokers TLS em 8883 + `DISTORRENT_MQTT_BROKERS`, fallback por perna, `webpki-roots` e credenciais por URL/ambiente | disponibilidade dos brokers públicos não medida |
| 9.3 | Adaptive Delivery | Parcial | `adaptive_route.rs` + 7 testes, integração no pedido de caminho | métricas limitadas (RTT observado) |
| 9.4 | Self-Healing | Completa no código | orçamento 30/10 min, backoff/jitter, 5 testes | partição longa real |
| 9.5 | Local Community Mode | Completa no código | fila offline + reconciliador + frames LAN no motor + testes | teste em dois dispositivos reais |
| 10 | Network Map | Completa no código | componente + modelo puro + 10 testes, sem IP/fingerprint | validar nos shells |
| 11 | Data Integrity Guardian | Completa no código | `integrity.rs` + Guardian no download real + testes | corrupção real entre peers |
| 12 | Adaptive Resource Manager | Completa no código | `resource_manager.rs` + `resources.rs`: CPU/RAM/disco/bateria/online, limites persistidos, painel nos dois shells, monitor de 20 s, `setMaxTransfers` no download, 10 core + 1 Tauri + 7 TS | sem CPU/RAM no Android; validação em dispositivo real |
| 13 | Community Memory | Completa no código | core + UI + 12 testes Rust + 7 TS + sync distribuída | teste multi-dispositivo real |
| 14 | Universal Activity Stream | Completa no código | auditoria autorizada, cursor, filtros/pesquisa, UI + 8 TS | — |
| 15 | Presence Engine | Completa no código | TTL, `since`, sessão por aparelho com sync assinada, visibilidade e UI nos dois shells, 11 Rust + 3 TS | sync entre aparelhos reais da mesma conta não exercitada |
| 16 | Apps P2P | Parcial (contrato completo; sem runtime) | manifesto assinado, pacote `.zip` verificado, persistência atômica, grants UI nos dois shells, cotas de CPU/memória/rede/armazenamento, 20 Rust + 5 appzip + 4 TS | sem runtime isolado/sandbox de SO; nenhum código de app é executado |
| 17.1 | Chamadas adaptativas | Parcial | teto 16, topologia/aviso, 9 TS | teste real com peers e perda medida |
| 17.2 | Objetos colaborativos | Completa no código; não validada em chamada real | `collabObjects.ts`, `callCollab.ts`, `CollabBoard.tsx` nos dois shells, transporte no `callManager`, 32 testes (14 + 11 + 7) | dois peers reais; autoria de quem já saiu não é reconstruída |
| 18 | Updates Windows | Completa no código | manifesto 2-de-3, rollback, testes | auto-update real instalado |
| 18 | Updates Linux/Android | Completa no código; builds reais executados | código de update/rollback, gate de manifesto, docs, `.deb`/AppImage e APK gerados nesta etapa | instalação real de update nesses sistemas |
| 19 | Segurança contra abusos | Completa no código | quotas, reputação, limites, integridade, TLS dos brokers e recusa de réplica por consentimento/quota | auditoria contínua e teste de abuso entre peers reais |
| 20 | Interface e experiência | Parcial | Activity/Memory/Network Map/diagnóstico/armazenamento/dispositivos/presença/quadro colaborativo/apps | runtime de apps e validação em dispositivos reais |
| 21 | Testes e validação | Parcial | 540 core + 115 Tauri + 1130 TS verdes | dois peers, três dispositivos, Áudio/Vídeo, Linux/Android |
| 22 | Implantação e distribuição | Completa no código; release publicada | workflows em `.local-ci/`, scripts de release, nota `1.2.0`, bump enviado, quatro assets e manifesto | validação do auto-update instalado |
| — | Release 1.2.0 + auto-update | Publicada; auto-update instalado não validado | tag `v1.2.0`, quatro assets, manifesto 2-de-3, `PASS`, `.exe` público conferido e Latest | instalação de uma versão anterior atualizando sozinha |
| — | Correção 1.2.1 (conta existente) | Publicada | commits `89206fc`, `6e47046` e `4c182f2`; tag `v1.2.1` com quatro assets e manifesto 2-de-3, `PASS`, `.exe` público com SHA256 conferido, MOTW/Defender sem ameaças e Latest; banco real migrado com identidade preservada | atualizar de 1.2.0 para 1.2.1 pelo auto-update instalado |

## Próximas tarefas

1. Definir e implementar o runtime isolado de apps (sandbox de SO ou WebView
   dedicado) antes de executar qualquer código; o contrato, a distribuição e as
   cotas já estão prontos e testados.
2. Validar nos dois shells Network Map, painel de armazenamento, retenção por
   servidor e Activity; testar migração, transferência de propriedade, fan-out,
   objetos colaborativos, Local Community e réplica remota entre dispositivos
   reais; validar áudio/vídeo/tela e corrupção real.
3. Validar o relay TLS contra falha de broker e NAT restritivo, medindo
   disponibilidade e tempo de upgrade para o caminho direto.
4. Instalar uma versão anterior e confirmar que o auto-update detecta a
   `1.2.0-alpha`, baixa, verifica o manifesto e reinstala sozinho.
5. Manter este arquivo atualizado; não declarar teste não executado.

## Bloqueios

- Teste manual de áudio (soundboard), dois peers, câmera/microfone/tela e
  auto-update dependem de instalação e dispositivos disponíveis.
- O pareamento da migração em dois aparelhos ainda não foi executado.
- A transferência de propriedade ainda não foi exercitada com dois clientes reais.
- O fan-out entre três dispositivos tem simulação/teste, mas não execução real.
- A réplica remota tem transporte e testes unitários, mas não foi exercitada
  entre dois peers reais.
- Apps P2P não têm runtime isolado; nenhum código de app é executado.
- Os builds Linux (`.deb`/AppImage), Android arm64 e Windows foram executados e
  os assets publicados; a instalação real do update continua pendente.
- Os brokers públicos em TLS reduzem exposição, mas a disponibilidade e a
  resistência a bloqueio de rede não foram medidas.
