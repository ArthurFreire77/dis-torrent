# Segurança

O DisTorrent é um projeto educacional de rede P2P. Este documento descreve as
garantias reais, as ameaças tratadas e os limites que continuam abertos — sem
prometer anonimato que o código não entrega.

> **Uso responsável.** O projeto não deve ser usado para fins ilegais; o autor
> não se responsabiliza pelo uso indevido. Se você encontrou uma falha, reporte
> de forma privada, não em issue pública com detalhes.

## 1. Reportando uma vulnerabilidade

Use o **security advisory privado** do repositório no GitHub. Não abra issue ou
PR público com detalhes de exploração. Inclua versão, plataforma, passos
reproduzíveis e o impacto observado.

## 2. Escopo

Proteções implementadas e cobertas por teste:

- Identidade ed25519 + fingerprint blake3 (`identity.rs`).
- Handshake e sessão (`net/transport.rs`): transcript ed25519 + X25519 efêmero
  + HKDF-SHA256 + ChaCha20Poly1305.
- Envelope de mensagem assinado (`protocol.rs`), revalidado pelo receptor.
- Storage local (`storage.rs`), schema v15, com regras, auditoria, reputação e
  denúncias.
- **Storm:** nomes validados, anti-spam pós-assinatura, moderação por servidor,
  Safety Number e rate limits de reação.
- **Cofre portátil `.stormvault`:** export/import/backup cifrado e modo pânico.
- **Release e build:** manifesto binário assinado 2-de-3, rotação de chaves,
  piso de epoch, atestação entre peers e quarentena por política.

**Fora de escopo:** anonimato de rede (o IP é visível ao peer), malware no
dispositivo do usuário e acesso físico/local à máquina.

## 3. Garantias exatas

- **Pseudonimidade.** A identidade é um par de chaves, sem e-mail, telefone ou
  cadastro. Seu IP é visível a quem você conecta.
- **Privacidade de conteúdo.** No modo Seguro (o padrão), DMs são cifradas de
  ponta a ponta. Um observador de rede vê metadados: quem fala com quem, quando
  e o tamanho. O modo Sem segurança desliga a cifra e existe só para depuração.
- **Torneamento opcional.** O modo Tor (`privacy.mode = full`) roteia o tráfego
  Direct **e** o relay pelo SOCKS5 do daemon Tor local
  (`DISTORRENT_TOR_ADDR`, padrão `127.0.0.1:9050`). O número de saltos é
  configuração do daemon; o app não controla nem verifica. Announce, descoberta
  LAN, DHT, PEX e STUN ficam desligados; handshakes inbound diretos são
  recusados; trocar para o modo derruba sessões diretas vivas. Se o SOCKS5 cai,
  o dial falha fechado — nunca cai para conexão direta.
- **Privacidade local no desktop.** A chave privada fica no keyring do SO
  (DPAPI, Secret Service ou Keychain) ou selada por senha; não há texto claro no
  SQLite em contas novas. No Android, a limitação é descrita na seção 5.
- **Backup portátil.** O `.stormvault` usa Argon2id + ChaCha20Poly1305, com
  header autenticado e identidade amarrada ao conteúdo. Ver
  [`docs/STORMVAULT.md`](docs/STORMVAULT.md).

## 4. Ameaças e mitigações

| Ameaça | Mitigação | Residual |
|---|---|---|
| **Impersonation** | Handshake assina o transcript com ed25519; o fingerprint deriva da pubkey. Para um fp já conhecido, outra pubkey é recusada (`upsert_peer` + `register_and_run`) | Phishing de fingerprint; compare o Safety Number por voz ou QR |
| **Replay** | Nonces frescos de 16 bytes no transcript e contadores por direção na sessão | — |
| **MITM** | Os dois lados assinam fps, nonces e chaves efêmeras X25519 | — |
| **Mensagem forjada ou adulterada** | Envelope assinado sobre bytes canônicos; o receptor revalida sempre | — |
| **Spoof de autoria** | `author_fp` precisa ser igual ao peer autenticado da conexão | — |
| **Sequestro de fingerprint** | Pubkey completa travada por fp; fingerprint derivado nos dois esquemas | Colisão de 48 bits é inviável por acaso, mas o fp curto não é a defesa |
| **Convite ou endereço falso** | Conexão com `expected_fp` errado cai após o handshake | — |
| **Sybil** | Convite amarrado a fingerprint + PoW em servidor público + reputação persistente | Custo de identidade não é zero, mas também não é alto |
| **Spam e flood** | Gate no receptor pós-assinatura: 10 msgs/10 s por peer, dedupe de 60 s, links maliciosos derrubados; sessão preservada | Flood distribuído de muitos peers abaixo do teto |
| **Spam de reações** | Buckets por fingerprint autenticada, conversa, mensagem e global; dedupe; rejeição não persiste nem retransmite | Buckets em memória reiniciam com o app; reação que chega antes da mensagem é descartada |
| **Spoof de nome** | Gate NFC + skeleton + blocklist no core e unicidade por escopo; nomes da rede sanitizados | Fonte exótica fora do skeleton → denúncia e moderação |
| **Link malicioso** | `check_links` + listas do servidor; encurtador avisa ou cai conforme o nível | Domínio novo ainda não listado → denúncia |
| **Peer malicioso** | Vê apenas as DMs com ele; frames limitados a 1 MiB e JSON tipado | DoS por parsing é limitado, não impossível |
| **Roubo de chave** | Desktop: keyring ou cofre selado; nunca em log nem na UI | Malware com acesso ao login/memória; Android com root lê o sandbox |
| **Vazamento de metadados** | Broadcast LAN anuncia fp + nickname (necessário para discovery) | Modo stealth/intervalo variável não existe |
| **Release falsa** | Manifesto canônico assinado 2-de-3, chaves offline, hash e tamanho do manifesto | Quem controlar 2 das 3 chaves assina qualquer coisa |
| **Download adulterado** | HTTPS + allowlist de hosts + revalidação de cada redirect + SHA-256/tamanho do manifesto; `.part` é apagado em divergência | Comprometimento do build que assina não é detectado |
| **Rollback** | `security_epoch` monotônico + piso local + `min_security_epoch`; epoch abaixo do piso = `OBSOLETO` | O piso só cresce para valores já aceitos |
| **Replay de atestação** | Nonce de 32 bytes por consulta, binding ao transcript e ao fp; nonce consumido | Sem chaves locais, o estado fica `NAO_VERIFICADO` (informação, não bloqueio) |
| **Manifesto falso por peer** | `BuildManifestPush` é re-verificado com as chaves locais; rate limit 4/10 s | Manifesto válido mais novo é aceito como informação |
| **DoS na atestação** | Buckets por peer, orçamento de falhas antes da verificação, 16 verificações simultâneas e tetos de corpo | Muitas identidades multiplicam o custo |
| **Comprometimento de chave de release** | Limiar 2 exige duas chaves; rotação exige duas assinaturas do conjunto atual e continuidade | Duas chaves comprometidas = autoridade tomada |

## 5. Onde a chave privada vive

### Desktop (Windows, Linux, macOS)

| Onde | O que fica | Quem lê |
|---|---|---|
| Keyring do SO | chave privada protegida pelo login | o processo do usuário; malware no mesmo login |
| `distorrent.db` `identity.secret` | **nada** em conta nova com keyring ou senha | — |
| `identity.secret` com `vault.on = 1` | blob ChaCha20Poly1305 + Argon2id | quem souber a senha |
| `identity.secret` legado | hex da chave até a migração | quem copiar a pasta |
| resto do banco | mensagens, contatos, comunidades, perfis e reações | quem copiar a pasta (texto claro) |
| `backups/*.stormvault` | cofre selado por chave derivada do segredo | quem tiver o keyring |

**Atacante com cópia da pasta de uma conta já migrada, sem keyring e sem
senha:** não obtém a chave, não assina como o usuário, não abre os backups
automáticos nem um `.stormvault` com senha. **Consegue** ler o banco: histórico,
contatos, fingerprints, comunidades, perfis, reações e metadados de rede. Isso é
inerente a um app local sem cifra de banco; a proteção é o login do SO e a
permissão da pasta.

**Ressalva honesta:** numa instalação legada em que o keyring nunca funcionou, a
chave ainda está em hex no SQLite até a migração rodar. Copiar a pasta nesse
estado entrega a conta. O app tenta migrar em todo boot; se o keyring não
responde, ele não apaga o texto claro (perderia a conta) e registra o aviso. A
exposição termina quando o keyring volta ou o usuário define uma senha de cofre.

### Android

Este build **não** usa Android Keystore e não tem keyring no APK. A chave fica
no SQLite dentro do sandbox do app, com `allowBackup="false"`, o que impede
backup de nuvem/ADB padrão. Isso não é a mesma garantia do desktop:

- aparelho com root (ou exploit equivalente) lê a chave;
- um backup físico autorizado pode incluí-la;
- não há proteção por hardware (StrongBox/TEE) neste caminho.

A mitigação real hoje é senha de cofre (`vault.on`) + `.stormvault` guardado fora
do aparelho. Não fingimos que existe keystore.

## 6. Privacidade de rede

### Bootstrap HTTP

`DISTORRENT_BOOTSTRAP_URL` é **desligado por padrão** e não tem endpoint
embutido. Quando ativado, o announce a cada 30 s (modos normal/encrypted) envia
ao tracker: fingerprint, IP público, nickname e porta TCP. O lookup de amigos
pendentes revela que você quer falar com aquele fingerprint. O operador do
tracker pode mapear fp ↔ IP ↔ nickname — é o custo de “encontrar sem IP manual”.

Em `proxy` ou `full`, o announce é pulado inteiro: o cliente HTTP não passa pelo
SOCKS5 e uma chamada direta vazaria o IP real.

### Chamadas

O modo Tor protege o transporte, mas **não cobre WebRTC/STUN**: o ICE usa
sockets UDP próprios, fora do SOCKS5 do app. Nesses modos, os servidores públicos
de STUN/TURN saem da lista de ICE e a UI marca a chamada como “não anônima”. A
chamada segue possível na LAN e com o TURN que você configurou. Anonimato real de
mídia exige TURN via Tor ou VPN transparente.

### Logs

Nunca registramos chave privada, corpo de mensagem ou segredo de sessão. Os logs
cobrem conexões, handshakes (fingerprints), estados e erros de protocolo. O
painel de diagnóstico permite ocultar fingerprints, apelidos, portas e endereços
antes de copiar o relatório; nada é enviado automaticamente.

## 7. Rate limits e tetos de recurso

Todo caminho de entrada tem limite em dois andares: **throttle** (excedente
descartado, sessão preservada; o protocolo reenvia) e **kill** (flooding
deliberado encerra a sessão). Taxa e tamanho são independentes. Defaults podem
ser ajustados por `DISTORRENT_LIMIT_*`; o snapshot sai por `net_limits`.

| Camada | Throttle por peer | Kill por peer | Global |
|---|---|---|---|
| TCP inbound (accept) | 30/10 s, burst 20 (por IP) | — | 120/10 s |
| Handshakes concorrentes | 64 vagas | — | 64 vagas |
| Sessões online | — | — | 256 |
| Frames de sessão | 1200/10 s, burst 800 | 6000/10 s | 6000/10 s |
| Bytes de sessão | 128 MiB/10 s, burst 64 MiB | 640 MiB/10 s | — |
| Discovery UDP | 15/10 s, burst 10 (por IP) | — | 300/10 s |
| Hello novo via relay | 12/10 s, burst 8 | — | — |
| Pedidos de chunk | 200/10 s, burst 120 | — | — |
| Sinalização de chamada | 240/10 s, burst 160 | — | — |
| FriendRequest | 20/10 s, burst 12 | — | — |
| Atestação de build | 10/10 s, burst 6 | — (descarta) | 16 simultâneas |
| Push de manifesto | 4/10 s, burst 2 | — (descarta) | — |
| Falhas de atestação | 3/10 s, burst 2 | — | — |
| Dials outbound | — | — | 64 concorrentes |
| Public join | 6/10 s, burst 3 | — | — |

## 8. Camada Storm

### Anti-spam

A ordem no receptor é sempre **depois** da verificação de assinatura:

1. **Flood** — 10 mensagens/10 s por peer. Excedente descartado, reputação −5,
   sessão preservada.
2. **Duplicada** — `blake3(autor|corpo lower)` com janela de 60 s; replay do
   mesmo conteúdo cai (−2).
3. **Links** — `check_links`: domínios maliciosos e listas do servidor derrubam
   (−8); encurtadores avisam no `medium` e caem no `high`.
4. **Proof-of-work** — `PowChallenge::fresh(bits)`: 8 bits no `medium`, 12 no
   `high`. Verificado pelo dono antes de o membro valer em servidor público.
5. **Reputação** — `new → trusted (≥20) / suspicious (≤−10) / banned (≤−30)`,
   persistida em SQLite e visível por `reputation_get`. `reportUser` = −10 +
   auditoria.

O cliente tem `warnBeforeSend` e `LocalRateGate` para feedback, mas o core é
quem decide.

### Reações

`net/reaction_limit.rs` usa a fingerprint autenticada da sessão, a conversa e a
mensagem; o payload não escolhe o reator. Buckets: peer (burst 5, 1/s),
conversa (burst 10, 3/s), mensagem (burst 2, 2/s) e global (burst 100, 50/s).
Duplicatas de estado são ignoradas antes de consumir token; rejeições não são
persistidas, emitidas nem retransmitidas. Os mapas têm teto e expiração de 60 s.
Antes de persistir, o receptor confirma que a mensagem existe e pertence à
conversa.

### Nomes

Validação em tempo real na UI (`NameField`) e revalidação no core:

- NFC + trim + colapso de espaços; tamanho por tipo (2–32 / 3–64 / 2–40).
- Bloqueio de `< > " ' \ ``, controles, zero-width e overrides bidi.
- Só letras, números, espaço, `_ - .`; canal exige minúsculas e hífen.
- Blocklist PT-BR + EN + palavras do servidor, comparada por **skeleton**
  (`4dm1n`, `аdmin` cirílico e `café/café` caem do mesmo jeito).
- Reserva de cargos (`admin`, `moderador`, `storm oficial`, …).
- Anti-spoof: unicidade por skeleton no escopo + distância de edição 1.
- Sugestões e nome aleatório (`random_name`).

### Moderação e auditoria

`ServerRules { spam_level, banned_words, blocked_domains, moderators,
shadow_banned }` é lido/escrito por `server_rules_get/set` (set só pelo dono;
listas sanitizadas com teto 200/50/500). `moderate(cid, action, target, reason)`
aceita `ban/unban/mute/unmute/shadow_ban/unshadow/delete_msg`; a permissão é dono
OU moderador listado OU bit `PERM_BAN/MUTE/DELETE` no cargo. Dono e o próprio
autor nunca são alvo. `delete_msg` só apaga mensagem de canal daquele servidor.
Tudo gera `AuditEntry` sanitizada em `audit_log`, lida por `audit_list`.
`report_user` registra −10 e uma entrada `report`.

### Limitações do Storm

- Nome de **cargo** e de **bot** ainda usa trim clássico; o backfill do gate
  completo está pendente.
- PoW só vale em servidor público; em DM a amizade aceita é o gate.
- Metadados (quem fala com quem, quando, tamanho) continuam visíveis.
- Sybil não tem solução criptográfica; convite + PoW + reputação mitigam.
- No Android a chave ainda fica no SQLite do sandbox (seção 5).

## 9. Autenticidade de release

A regra central:

> **GitHub Releases é distribuição, não autoridade.** O GitHub diz onde o
> arquivo está; o manifesto assinado diz o que pode ser instalado.

- O manifesto `distorrent-manifest.bin` é binário canônico, não JSON. Lista
  versão, canal, commit, epoch, arquitetura, tamanho, SHA-256 e URL de cada
  asset. O decodificador re-encoda e recusa qualquer coisa que não seja
  byte-a-byte idêntica.
- A assinatura cobre
  `BLAKE3("distorrent/v1|release-manifest|" || corpo)`; `key_id` é
  `BLAKE3(pubkey)[..8]`. O domínio separado impede reutilizar assinatura de
  mensagem, convite ou rotação.
- **2 de 3 é o padrão.** `key_id` duplicado conta uma vez; desconhecido é
  ignorado; assinatura inválida de chave conhecida aborta a verificação. Chave
  em `revoked_key_ids` não conta.
- A raiz de confiança vem só da constante compilada `TRUST_SET_BOOTSTRAP`
  (epoch 1, limiar 2 de 3). **Não existe override em runtime** — nem env, nem
  arquivo, nem comando. Sem a constante, nada é verificado e o atualizador não
  oferece update (fail-closed).
- O piso `max(piso_local, min_security_epoch)` recusa downgrade mesmo com duas
  assinaturas válidas. Revogações aceitas são persistidas e permanentes.
- O download exige HTTPS, host na allowlist, revalidação de cada redirect,
  tamanho e SHA-256 iguais ao manifesto. O arquivo só é renomeado de `.part`
  depois da conferência. `update_apply` refaz hash, caminho, symlink e
  `canonicalize` imediatamente antes de executar.
- Android soma um segundo controle: o SHA-256 do certificado do APK baixado
  precisa ser igual ao do app instalado, senão o intent é recusado.

O contrato completo do updater, a rotação de chaves e as regras de recusa estão
em [`docs/RELEASE_TRUST.md`](docs/RELEASE_TRUST.md).

### O que isso não prova

- **Procedência do artefato não é integridade do processo.** A assinatura de
  identidade de um peer prova posse da chave, não que o executável dele está
  intacto.
- **Não há atestação de hardware.** TPM, IMA e Android Key Attestation não
  produzem prova verificável neste build. `hardware.proof_available` é sempre
  `false`, recalculado pelo receptor; um peer não se auto-promove.
- **Auto-integridade está `UNAVAILABLE`.** Não há caminho que grave o SHA-256
  esperado do executável; gravar o hash do instalador seria `DIVERGE` garantido.
- **Dois controles locais derrotam a verificação.** Quem pode gravar no
  `distorrent.db` muda o piso/chaves; quem pode gravar na pasta troca o
  executável. A camada protege contra origem remota comprometida, não contra
  máquina local comprometida.
- **Duas chaves comprometidas = autoridade tomada.** O limiar protege contra
  uma. Perder duas ao mesmo tempo não tem recuperação criptográfica dentro do
  modelo.
- **Não há log público de transparência.** Quem controla o GitHub pode esconder
  uma release, embora não consiga assinar uma falsa sem 2 de 3 chaves.
- **Não há build reprodutível verificado.** O commit é assinado, mas o cliente
  não reconstrói o binário para comparar.
- **Não há sandbox de execução.** Depois que o instalador é iniciado, o app não
  controla o que ele faz; um `.deb` é entregue ao sistema sem validação de
  pacote.

## 10. Defender, Authenticode e integridade do binário

O Defender já classificou o instalador NSIS como
`Program:Win32/Contebrew.A!ml`. O sufixo `!ml` indica heurística de machine
learning, não assinatura de família conhecida. O gatilho acompanha a embalagem,
não o payload: o `distorrent.exe` puro passa limpo, inclusive com
Mark-of-the-Web.

A medição que isolou a causa: o mesmo payload e o mesmo Inno Setup, com
`Compression=lzma2/max`, era acusado; com `lzma2/fast`, passava. O projeto fixou
`lzma2/fast` em `installer/distorent.iss` e abandonou o NSIS. Custa cerca de
1 MB e evita o navegador bloquear o download.

Antes de publicar no Windows:

```powershell
.\scripts\build-installer.ps1 -Scan
```

O `-Scan` aplica `Zone.Identifier`, roda `MpCmdRun.exe -ScanType 3` e exige
`found no threats` (exit 0). Exit 2 = ameaça; qualquer outro = inconclusivo.
Nunca publique sem esse teste no arquivo que será distribuído.

**Authenticode continua ausente** (`NotSigned`) porque não há certificado de
code signing. Não é a mesma garantia do manifesto:

| Mecanismo | Cobre | Estado |
|---|---|---|
| Manifesto Ed25519 2-de-3 | artefato publicado: versão, hash, URL, arquitetura | implementado |
| Authenticode | executável no disco, para SmartScreen/Defender | ausente |
| Assinatura do APK | APK contra o app instalado | implementado |

Ausência de Authenticode não significa arquivo adulterado; presença de manifesto
não substitui Authenticode. Para conferir manualmente, compare o SHA-256 com o
`digest` da API do GitHub ou com o hash divulgado junto ao anúncio:

```powershell
Get-FileHash .\DisTorrent_<versao>_x64_setup.exe -Algorithm SHA256
gh api repos/ArthurFreire77/dis-torrent/releases --jq '.[0].assets[] | {name, digest}'
```

Se o Defender acusar um build, não publique: confirme com MOTW, submeta o
arquivo exato em <https://www.microsoft.com/en-us/wdsi/filesubmission> (fluxo
“Software developer”) e guarde o número do caso. SmartScreen “app não
reconhecido” é falta de reputação, não detecção; o caminho definitivo é assinar
o instalador e acumular downloads.

## 11. Cofre portátil: modelo de ameaça

- Quem tem o arquivo **e** a senha tem a conta (by design; não há servidor para
  recuperar).
- Sem a senha, Argon2id (19 MiB, t=2) encarece a força bruta por tentativa.
- A chave privada nunca fica em claro no disco no desktop; só no keyring ou
  dentro do payload cifrado.
- Header inteiro como AAD + `payload_len`/`payload_hash`: truncamento, colagem
  ou adulteração são detectados antes/depois da KDF.
- A identidade é amarrada ao conteúdo: fingerprint, header e chave privada
  precisam derivar a mesma pubkey. Um arquivo com senha conhecida não monta uma
  identidade “vitrine” com a pubkey de outra pessoa.
- Backups automáticos usam chave derivada em RAM e dependem do segredo do
  keyring; copiar a pasta sozinho não os abre.
- Modo pânico apaga cofre e backups locais; um `.stormvault` externo continua
  válido para restaurar.

Detalhes de formato e migração em [`docs/STORMVAULT.md`](docs/STORMVAULT.md).

## 12. Limitações assumidas

1. **Não é anonimato.** É pseudônimo + E2E de conteúdo. O IP aparece para o peer
   direto e o relay vê metadados de sessão.
2. **Discovery LAN expõe presença** na rede local, exceto em `proxy`/`full`,
   onde broadcaster, mDNS e UPnP/NAT-PMP ficam desligados na fonte.
3. **Sem fallback de keyring no desktop.** Sem keyring e sem senha, criar conta
   falha e pede senha; a chave nunca cai em texto claro.
4. **A composição criptográfica é nossa**, embora as primitivas sejam de
   biblioteca. O handshake está documentado em
   [`PROTOCOL.md`](PROTOCOL.md) e em `protocol.rs`.
5. **O Tor não é “7 saltos”.** O app conecta ao SOCKS5 do seu daemon; o circuito
   é configuração dele.
6. **Mídia não passa pelo proxy.** WebRTC usa UDP direto; a UI avisa.
7. **Sem atestação de hardware e sem build reprodutível.** Ver seção 9.
8. **Android não tem keystore neste build.** Ver seção 5.
