# DisTorrent — Estado de Desenvolvimento

> Documento de continuidade. Registra o que foi verificado no código e nos testes,
> não o que a interface promete. Atualizado ao fim de cada bloco.

## Versão e linha de base

- Última release publicada: `1.1.82-pre-alpha` (tag `v1.1.82`).
- `package.json`, `tauri.conf.json` e `Cargo.toml` (app) estavam em `1.1.82-pre-alpha`.
- A especificação citava `1.1.83`; essa versão não existia no código nem em tags.
- Decisão do dono: tentar `1.2.0-pre-alpha` com atualização automática; se o
  pipeline não fechar, permanecer na linha `1.1.83`.
- `origin/main` está em `43d5fb9`; o `main` local está 15 commits à frente,
  ainda sem push.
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

- A especificação DI cita `1.1.83`, mas o código, as tags e a última release
  continuam em `1.1.82-pre-alpha`. Nada foi bumpado nem publicado.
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
  registro real; push, tag e release continuam dependentes de autorização.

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

Quatro auditorias somente-leitura foram executadas antes das correções:

1. **Armazenamento distribuído.** Não existe motor de replicação, quotas por
   servidor, IMR ou proteção automática da última cópia. O catálogo de arquivos
   crescia sem teto e o KV de chunk hashes era peso morto. O Storage Guard desta
   etapa fechou o crescimento básico com teto por dono/global e retenção de 30
   dias; contribuição de 1–10 GB, quota por servidor, IMR e evicção inteligente
   continuam ausentes.
2. **Identidade e experiência.** A migração entre dispositivos está mesclada na
   `main`, mas ainda não foi validada com dois aparelhos; a transferência de
   propriedade de servidor está implementada no core desde `e9ed97a`, com prova
   assinada pelos dois lados, e também aguarda teste real. O texto de UI que
   prometia transferência foi corrigido. Presença e mapa de rede exigem validação
   de privacidade e de estado real antes de evoluir.
3. **Release/auto-update.** O cliente compara o núcleo `N.N.N`, exige manifesto
   assinado 2-de-3 e trust root embutida. Publicar `1.2.0` exige tag `v1.2.0`,
   manifesto `1.2.0-pre-alpha`, quatro assets e `verify-release.mjs` com `PASS`.
4. **Rede P2P.** O relay MQTT público é ponto único de falha e não usa TLS; o
   core só liga o DHT com `DISTORRENT_DHT=1`, enquanto o app força a variável; o
   STUN cacheava falha por 60 s; o punch enviava sonda UDP para a porta TCP. As
   três últimas foram corrigidas nesta etapa: falha do STUN expira em 10 s, o
   cache é invalidado ao trocar de modo e o punch virou TCP-only com a porta
   externa correta. O relay sem TLS e a política de DHT no core seguem pendentes.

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
| 2026-12-11 | `cargo clippy --lib` (`src-tauri`) | sem erros; 18 avisos preexistentes |

Não houve teste manual com dois peers reais, validação de câmera/microfone/tela,
áudio do soundboard, transferência de propriedade entre dois clientes, pareamento da
migração em dois aparelhos, build Linux/Android nem instalação de auto-update nesta
etapa.

## Matriz de funcionalidades

> Preenchida com evidência de código/teste. “Interface existe” não equivale a
> “backend implementado”.

| Área | Estado | Evidência | Próximo passo |
|---|---|---|---|
| Chamadas 1:1 com privacidade | Completa no código | `5e14b33` + testes | teste manual com dois peers |
| Autorização de estado de comunidade | Completa no código | `3313def` + testes | teste com dono e membro reais |
| PEX com vínculo social | Completa no código | `3313def` + teste | validar em rede |
| Storage Guard de anúncios | Parcial | `017eda4`, `84a9b80`, `e57e502`, `40e7160`, `abe591c` + testes | quota por servidor, IMR e contribuição |
| NAT/STUN/punch TCP | Corrigido no código | `9832120` + testes | validar em NAT real com dois peers |
| Soundboard nas chamadas | Corrigido no código | `915bfdb` + 1012 testes | validar áudio com dois peers reais |
| Sair do grupo | Completo no código | `ba68d05` | validar dono e membro em dois clientes |
| Replicação/última cópia | Ausente | auditoria de armazenamento | projetar antes de implementar |
| StormVault | Parcial | backup local e testes existentes | validar restauração completa |
| Migração entre dispositivos | Completa no código, não validada em dois aparelhos | `4d4a686`, `2d944b0`, `73a536d` + testes do protocolo | testar pareamento real; avaliar revogação |
| Transferência de propriedade | Completa no código, sem teste em dois peers | `e9ed97a`, `8ce65a7` + 7 testes Rust e 11 TS | testar oferta, aceite e sincronização offline |
| Network Map/Activity/Memory | Não validada | diagnóstico local sem IP; anúncio hasheado em `bbca1cb` | derivar o inbox do relay |
| Presença distribuída | Parcial | store/presença existentes | sincronização multi-dispositivo |
| Release 1.2.0 + auto-update | Pendente | pipeline existente | executar só com autorização |

## Próximas tarefas

1. Validar o soundboard com dois peers reais: voz, efeitos, mute por pessoa e
   modo relay. Depende de instalação e dispositivos disponíveis.
2. Testar o pareamento da migração em dois aparelhos reais, incluindo a senha do
   cofre e a limpeza do aparelho antigo.
3. Fazer push dos commits quando o dono autorizar.
4. Derivar o inbox do relay (`distorrent_r_<fp>`), com migração compatível; o
   anúncio público já usa tópico hasheado.
5. Testar a transferência de propriedade entre dois clientes reais: oferta,
   aceite, expiração, membro offline sincronizando e recusa de prova forjada.
6. Evoluir o Storage Guard: quota por servidor, contribuição de 1–10 GB, IMR com
   proteção da última cópia e registro honesto de indisponibilidade.
7. Só então preparar `1.2.0-pre-alpha`: notas verificáveis, bump, builds Windows/
   Linux/Android, manifesto assinado, `PASS` e teste real de auto-update.
8. Manter este arquivo atualizado a cada bloco; não declarar teste não executado.

## Bloqueios

- Teste manual de áudio (soundboard), dois peers, câmera/microfone/tela e
  auto-update dependem de instalação e dispositivos disponíveis.
- O pareamento da migração em dois aparelhos ainda não foi executado.
- A transferência de propriedade ainda não foi exercitada com dois clientes reais.
- A publicação da release não foi autorizada nesta etapa.
