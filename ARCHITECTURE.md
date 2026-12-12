# Arquitetura

O DisTorrent é um mensageiro P2P: o motor Rust é a autoridade sobre identidade,
rede, storage e permissões; a interface apenas consome o que o motor expõe. Esta
página descreve as camadas, as dependências permitidas e as decisões que não
devem ser desfeitas.

## 1. Princípios

- **P2P-first e local-first.** Nenhum backend central é obrigatório. O app
  funciona em LAN e offline; serviços auxiliares são explícitos, opcionais e
  substituíveis.
- **Crypto-first.** Identidade, assinatura, sessão e cofre usam primitivas
  maduras (`ed25519-dalek`, `x25519-dalek`, `chacha20poly1305`, `hkdf`,
  `blake3`, `argon2`). Nenhuma primitiva é escrita à mão.
- **Autorização no core.** A UI pode esconder um botão, mas nunca é a fonte de
  permissão. Todo comando sensível é validado no motor.
- **Estado honesto.** Recurso indisponível falha com mensagem explícita; não é
  simulado, e o indicador de rede nunca mostra “conectado” sem sessão.
- **Uma alavanca por ajuste.** Qualidade de tela, FPS e escala são definidos na
  captura, não repetidos no encoder.

## 2. Stack

| Domínio | Escolha | Motivo |
|---|---|---|
| Shell desktop | **Tauri 2 (Rust)** | WebKitGTK 4.1/soup3 no Ubuntu 24.04; mesma base para mobile |
| Motor | **`distorrent-core` (crate Rust pura)** | Sem dependência de UI/Tauri; reusável pelo host headless e pelos testes |
| Transporte | **tokio TCP + frames length-prefixed** | Sessão autenticada independente do transporte |
| Descoberta | UDP broadcast + mDNS | Zero infraestrutura na LAN |
| Internet | UPnP/NAT-PMP, STUN, hole punching, DHT mainline, relay MQTT | `net/natpmp.rs`, `stun.rs`, `dht.rs`, `relay.rs` |
| Túnel virtual | X25519 efêmero assinado + ChaCha20Poly1305; IP `fd9d::/64` derivado do fingerprint | `net/vtunnel.rs` |
| Sessão | X25519 efêmero → HKDF-SHA256 → ChaCha20Poly1305, nonce por direção | Primitivas RustCrypto; composição documentada |
| Identidade | ed25519-dalek 2 + blake3 | Fingerprint `blake3(pubkey)[0..12]` igual no Rust e no TypeScript |
| Storage | rusqlite (SQLite bundled, WAL) | Local-first real; a UI nunca acessa o banco direto |
| UI | React 18 + TypeScript strict + Vite | Desktop e mobile no mesmo código |
| Voz nativa Linux | webrtc-rs + Opus + cpal + GStreamer | WebKitGTK não oferece `RTCPeerConnection` |
| Android | Tauri 2 mobile | WebView com WebRTC quando disponível; o motor nativo continua no Rust |

## 3. Topologia de módulos

```
├─ distorrent-core/            # MOTOR (Rust puro, sem UI)
│  ├─ src/identity.rs          # ed25519, fingerprint, assinatura
│  ├─ src/protocol.rs          # envelope, frames, transcript, session key
│  ├─ src/storage.rs           # SQLite: kv, peers, conversations, messages, outbox
│  ├─ src/social.rs            # comunidades, canais, cargos, bots
│  ├─ src/release/             # manifesto, trust set, atestação, store
│  ├─ src/net/discovery.rs     # UDP broadcast LAN + mDNS
│  ├─ src/net/transport.rs     # TCP frames + handshake + sessão AEAD
│  ├─ src/net/engine.rs        # estado, heartbeat, reconexão, outbox, eventos
│  ├─ src/net/media_voice.rs   # mídia nativa Linux
│  └─ tests/                   # integração e E2E
├─ src-tauri/                  # CASCA (thin shell)
│  ├─ src/lib.rs               # commands → engine; eventos engine → WebView
│  ├─ capabilities/            # permissões Tauri 2
│  └─ tauri.conf.json          # bundle e CSP
├─ src/                        # UI
│  ├─ services/models.ts       # contrato TypeScript espelhando o core
│  ├─ services/tauri.ts        # invoke + listen (nativo)
│  ├─ services/browser.ts      # fallback honesto: sem rede, DISCONNECTED
│  ├─ app/                     # hooks: identidade, rede, mensagens, chamadas
│  ├─ designs/ThemeShell.tsx   # shell desktop
│  └─ mobile/MobileShell.tsx   # shell mobile
└─ host/                       # Community Host headless (tracker bootstrap)
```

**Regras de dependência:**

- UI → services → IPC → core. A UI não importa rede nem storage.
- `distorrent-core` não conhece Tauri, React ou WebView.
- Comandos sensíveis são validados no core; a UI não pode forjar estado.
- Novas features de rede/protocolo entram em [`PROTOCOL.md`](PROTOCOL.md)
  antes do código.

## 4. Fluxo de mensagem

```
UI composer
  → services.messageSend(conv, body)          [invoke]
  → engine.send_dm()                          [core]
     → MessageEnvelope::new (assina com a privada)
     → SQLite insert (status=sending)
     → peer online?  SIM → frame cifrado → ACK → status=delivered
                     NÃO → outbox (status=pending) → flush ao conectar
  → evento MessageStatus/MessageNew → UI atualiza relógio/check
```

No receptor: decifra → valida `author_fp == peer da conexão` → valida a
assinatura com a pubkey do PeerBook → valida a conversa → persiste → emite o
evento → devolve ACK. Nenhuma etapa confia no que a UI ou o remetente afirmam.

## 5. Rede e serviços auxiliares

A pilha inteira funciona sem serviço externo:

| Função | Como é feita | Arquivo |
|---|---|---|
| Descoberta LAN | UDP broadcast + mDNS, porta **45900** | `net/discovery.rs` |
| Conexão | TCP direto, listener padrão **51413** com fallback | `net/transport.rs` |
| Cifra | E2E no protocolo (ed25519 + X25519 + HKDF → ChaCha20Poly1305) | `net/transport.rs` |
| Storage | SQLite local em WAL | `storage.rs` |
| IP público | NAT-PMP e UPnP no roteador | `net/natpmp.rs` |
| Endereço reflexive | STUN | `net/stun.rs` |
| Atravessar NAT | Hole punching com frame de coordenação próprio | `net/engine.rs` |
| Achar peer distante | DHT mainline | `net/dht.rs` |
| Fallback de mídia | Relay LMTP sobre MQTT e TURN configurável | `net/relay.rs` |
| Túnel por peer | IP determinístico `fd9d::/64` | `net/vtunnel.rs` |

**Não há libp2p, QUIC nem circuit-v2 neste projeto.** A pilha é própria, sobre
tokio. Nenhum endpoint auxiliar tem padrão embutido, inclusive o tracker HTTP.

| Serviço opcional | Quando é útil | O que observa | Como hospedar |
|---|---|---|---|
| **Tracker HTTP** | Achar peers fora da LAN sem amigo em comum. Desligado por padrão | fingerprint, IP público, nickname, porta | `npm run host -- --bootstrap 8090` |
| **Broker MQTT** | Mais resiliência de announce/relay que o tracker | fingerprint + endpoint anunciado; nunca corpo de mensagem | Mosquitto, EMQX ou similar |
| **STUN** | NAT simétrico, para obter o IP reflexivo | IP público e momento da consulta | `coturn` num VPS |
| **TURN** | Mídia quando o ICE não fecha atrás de CGNAT simétrico duplo | volume e IPs; o RTP vai em DTLS | `coturn`, com credenciais |

**Regras duras:**

1. Nenhum endpoint é obrigatório; todos são configuráveis por ambiente.
2. Sem tracker, relay, broker ou STUN, quem se conhece continua conversando
   direto.
3. Internet degrada com honestidade: sem STUN/hole punching, o estado mostra
   `RECONNECTING`/`OFFLINE`, não um “conectado” falso.
4. Serviços auxiliares nunca recebem corpos de mensagem; o tráfego já sai
   cifrado do processo.
5. `DISTORRENT_NO_RELAY`, `_NO_TUNNEL`, `_NO_ANNOUNCE` e `_NO_DHT` derrubam
   cada peça isoladamente para depurar.

## 6. Identidade visual

O design é único e tratado como congelado; mudanças de layout exigem requisito
de produto e revisão, não são efeito colateral de uma feature. A paleta nasce
de `themedPalette` em `src/shared/theme.ts`, com fallback declarado por shell:

| Grupo | Tokens |
|---|---|
| Superfícies | `rail` `#1e1f22` · `sidebar` `#2b2d31` · `main` `#313338` · `composer` `#383a40` |
| Controles | `input` `#1e1f22` · `hover` `#35373c` · `selected` `#404249` · `border` `#26272b` |
| Painéis | `panel` `#2b2d31` · `footer` `#232428` |
| Acento | `accent` `#5865f2` · `accentHover` `#4752c4` · `link` `#00a8fc` |
| Semântica | `green` `#23a559` · `yellow` `#f0b232` · `red` `#f23f42` |
| Texto | `text` `#dbdee1` · `heading` `#f2f3f5` · `muted` `#949ba4` |
| Tema claro | `lbg` `#ffffff` · `lsidebar` `#f2f3f5` · `lrail` `#e3e5e8` · `ltext` `#060607` · `lmuted` `#5c5e66` · `lborder` `#e3e5e8` · `linput` `#ebedef` |

Os shells desktop e mobile **duplicam** os tokens localmente
(`src/mobile/MobileShell.tsx`) em vez de importar de um módulo comum. É dívida
conhecida: um token novo precisa ser adicionado nos dois lugares.

**Tipografia** (Google Fonts em `index.html`):

| Família | Pesos | Uso |
|---|---|---|
| Inter | 400, 500, 600, 700 | texto e UI |
| JetBrains Mono | 400, 600 | código, logs, identificadores |
| Space Grotesk | 500, 700 | títulos display |

**Escala e métricas:** espaçamento em múltiplos de 4/8/12/16; avatares de 40 px
(completo) e 32 px (compacto); raio 8 px (padrão), 16 px em cards maiores e
`999px` em badges. Transições de 150 ms em hover/active/focus e 200 ms em
transforms da rail. `prefers-reduced-motion` desliga animação globalmente.

**Breakpoints:** ≤ 860 px a coluna de membros some e o painel lateral vira
overlay; ≤ 768 px a rail colapsa e o app usa `MobileShell`.

**Ícones:** SVG inline em `src/shared/icons.tsx`, sem biblioteca externa.

## 7. Limites conhecidos

- **Mesh completo:** com N participantes, cada um envia N−1 fluxos. Acima de
  ~6 pessoas banda e CPU degradam; não há SFU.
- **Android em segundo plano:** sem foreground service a chamada pode cair.
- **Wayland:** compartilhamento de tela depende do portal ScreenCast; sem ele a
  mensagem é honesta e a voz continua.
- **Áudio do sistema:** indisponível no caminho nativo Linux e no Android.
- **Keyring:** desktop exige keyring ou senha de cofre; Android mantém a chave
  no SQLite do sandbox. O detalhe está em [`SECURITY.md`](SECURITY.md).
- **iOS:** não é alvo deste repositório.
- **Atualização:** a procedência do artefato é verificável; a integridade do
  processo em execução não. Ver [`docs/RELEASE_TRUST.md`](docs/RELEASE_TRUST.md).

## 8. Documentação relacionada

| Documento | Assunto |
|---|---|
| [`PROTOCOL.md`](PROTOCOL.md) | Frames, handshake, storage, comunidades, arquivos |
| [`SECURITY.md`](SECURITY.md) | Garantias, ameaças, rate limits, cofre e release |
| [`docs/MEDIA.md`](docs/MEDIA.md) | Voz, vídeo, tela e cancelamento de eco |
| [`docs/RELEASE_TRUST.md`](docs/RELEASE_TRUST.md) | Manifesto, updater e rotação de chaves |
| [`docs/STORMVAULT.md`](docs/STORMVAULT.md) | Cofre portátil `.stormvault` |
| [`docs/bots.md`](docs/bots.md) | Bots, schema v3 e ponte local |
