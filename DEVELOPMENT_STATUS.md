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
  - `017eda4` — Storage Guard mínimo para anúncios de arquivo.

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
- Testes cobrem renovação por dono, tentativa de sequestro, flood acima do teto,
  poda por dono/global, expiração e preservação do arquivo próprio.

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
4. **Rede P2P.** O relay MQTT público é ponto único de falha e não usa TLS; a DHT
   vem desligada por padrão; o STUN cacheia falha por 60 s; o hole punching usa
   porta TCP onde o endpoint é UDP. As correções de fio ainda não foram aplicadas.

## Validações executadas

| Data | Gate | Resultado |
|---|---|---|
| 2026-12-11 | `npm run typecheck` | passou |
| 2026-12-11 | `npm run lint` | passou |
| 2026-12-11 | `npm run test:unit` | 994 passaram, 0 falharam |
| 2026-12-11 | `npm run build` | passou |
| 2026-12-11 | `cargo fmt --all -- --check` | passou |
| 2026-12-11 | `cargo test --lib` | 401 passaram, 0 falharam |
| 2026-12-11 | `cargo clippy --lib --tests` | sem erros; avisos preexistentes |
| 2026-12-11 | testes novos de Storage Guard | 5 passaram (storage, netlimit e motor) |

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
| Storage Guard de anúncios | Parcial | `017eda4` + testes | quotas por servidor, retenção e IMR |
| Replicação/última cópia | Ausente | auditoria de armazenamento | projetar antes de implementar |
| StormVault | Parcial | backup local e testes existentes | validar restauração completa |
| Migração entre dispositivos | Ausente | auditoria de identidade | pareamento e revogação |
| Transferência de propriedade | Ausente | auditoria de identidade | fluxo com duas autorizações |
| Network Map/Activity/Memory | Não validada | UI e stores existentes | verificar dados e privacidade |
| Presença distribuída | Parcial | store/presença existentes | sincronização multi-dispositivo |
| Release 1.2.0 + auto-update | Pendente | pipeline existente | executar só com autorização |

## Próximas tarefas

1. Revisar e aplicar as correções da auditoria de rede em incrementos testáveis:
   DHT com opt-out, cache de falha do STUN menor e porta correta no punch.
2. Revisar o diff local e fazer push dos três commits quando o dono autorizar.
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
