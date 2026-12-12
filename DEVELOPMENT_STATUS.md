# DisTorrent — Estado de Desenvolvimento

> Documento de continuidade. Registra o que foi verificado no código e nos testes,
> não o que a interface promete. Atualizado ao fim de cada bloco.

## Versão e linha de base

- Última release publicada: `1.1.82-pre-alpha` (tag `v1.1.82`).
- `package.json`, `tauri.conf.json` e `Cargo.toml` (app) estavam em `1.1.82-pre-alpha`.
- A especificação citava `1.1.83`; essa versão não existia no código nem em tags.
- Decisão do dono: tentar `1.2.0-pre-alpha` com atualização automática; se o
  pipeline não fechar, permanecer na linha `1.1.83`.
- `origin/main` está em `857cd95`; os commits desta etapa ainda não foram enviados.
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
  - `1ce37d1` — mapa de identidades cheio não devolve burst.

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

### Storage Guard mínimo (`017eda4`)

- `FileAnnounce` passou a ter orçamento por peer e teto global no `NetLimiter`
  (`DISTORRENT_LIMIT_FILE_ANNOUNCE_*`), antes de qualquer escrita.
- O mesmo `file_id` só renova `created_at` para o mesmo dono; outro peer não
  sobrescreve nome, tamanho, hash nem a linha.
- Teto de 2.000 anúncios remotos por dono, 20.000 no total e expiração de 7 dias
  sem renovação; `my_seed_files` do próprio usuário nunca é podado.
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
- Exposição restante: os tópicos MQTT públicos de relé e anúncio ainda usam o
  fingerprint cru (`distorrent_r_<fp>` e `distorrent_a_<fp>`), legível por
  qualquer assinante do broker. A correção exige um identificador derivado e
  deve ser feita junto da migração de tópicos, sem quebrar clientes antigos.

## Auditorias concluídas

Quatro auditorias somente-leitura foram executadas antes das correções:

1. **Armazenamento distribuído.** Não existe motor de replicação, quotas por
   servidor, IMR ou proteção automática da última cópia. O catálogo de arquivos
   crescia sem teto e o KV de chunk hashes era peso morto. O Storage Guard desta
   etapa fecha o crescimento básico; contribuição de 1–10 GB, retenção de 30 dias
   e evicção inteligente continuam ausentes.
2. **Identidade e experiência.** Não há fluxo implementado de migração entre
   dispositivos nem de transferência de propriedade de servidor; o texto de UI
   que prometia transferência foi corrigido. Presença e mapa de rede exigem
   validação de privacidade e de estado real antes de evoluir.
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
| 2026-12-11 | `npm run test:unit` | 997 passaram, 0 falharam |
| 2026-12-11 | `npm run build` | passou ao fim do bloco A6/A7 |
| 2026-12-11 | `cargo fmt --all -- --check` | passou |
| 2026-12-11 | `cargo test --lib` | 412 passaram, 0 falharam |
| 2026-12-11 | `cargo clippy --lib --tests` | sem erros; avisos preexistentes |
| 2026-12-11 | testes novos STUN/punch/storage/catálogo/lotes/conexão/mapa | 14 novos + 1 ampliado, todos passaram |

Não houve teste manual com dois peers reais, validação de câmera/microfone/tela,
build Linux/Android nem instalação de auto-update nesta etapa.

## Matriz de funcionalidades

> Preenchida com evidência de código/teste. “Interface existe” não equivale a
> “backend implementado”.

| Área | Estado | Evidência | Próximo passo |
|---|---|---|---|
| Chamadas 1:1 com privacidade | Completa no código | `5e14b33` + testes | teste manual com dois peers |
| Autorização de estado de comunidade | Completa no código | `3313def` + testes | teste com dono e membro reais |
| PEX com vínculo social | Completa no código | `3313def` + teste | validar em rede |
| Storage Guard de anúncios | Parcial | `017eda4`, `84a9b80`, `e57e502`, `40e7160` + testes | quotas por servidor, retenção e IMR |
| NAT/STUN/punch TCP | Corrigido no código | `9832120` + testes | validar em NAT real com dois peers |
| Replicação/última cópia | Ausente | auditoria de armazenamento | projetar antes de implementar |
| StormVault | Parcial | backup local e testes existentes | validar restauração completa |
| Migração entre dispositivos | Ausente | auditoria de identidade | pareamento e revogação |
| Transferência de propriedade | Ausente | auditoria de identidade | fluxo com duas autorizações |
| Network Map/Activity/Memory | Não validada | UI e stores existentes; diagnóstico local sem IP | proteger tópicos MQTT com identificador derivado |
| Presença distribuída | Parcial | store/presença existentes | sincronização multi-dispositivo |
| Release 1.2.0 + auto-update | Pendente | pipeline existente | executar só com autorização |

## Próximas tarefas

1. Revisar o diff local e fazer push dos commits quando o dono autorizar.
2. Derivar o identificador dos tópicos MQTT públicos: hoje o fingerprint cru
   aparece em `distorrent_r_<fp>` e `distorrent_a_<fp>`. Planejar migração
   compatível com clientes antigos antes de remover o formato atual.
3. Projetar migração entre dispositivos com pareamento, expiração e revogação.
4. Projetar transferência de servidor com autorização do dono atual e do novo.
5. Evoluir o Storage Guard: quota por servidor, retenção configurável de 30 dias,
   IMR com proteção da última cópia e registro honesto de indisponibilidade.
6. Só então preparar `1.2.0-pre-alpha`: notas verificáveis, bump, builds Windows/
   Linux/Android, manifesto assinado, `PASS` e teste real de auto-update.
7. Manter este arquivo atualizado a cada bloco; não declarar teste não executado.

## Bloqueios

- Teste manual com dois peers, câmera/microfone/tela e auto-update dependem de
  instalação e dispositivos disponíveis.
- A publicação da release não foi autorizada nesta etapa.
