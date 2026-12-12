# DisTorrent

**Comunicação P2P descentralizada, local-first e cifrada de ponta a ponta.**

Sem servidor central, sem cadastro, sem e-mail e sem telefone. A identidade é um
par de chaves ed25519 que vive no seu dispositivo: não há conta para criar nem
senha para esquecer.

> **Projeto educacional.** O DisTorrent existe para estudar rede P2P na prática:
> identidade criptográfica, NAT traversal, DHT, hole punching e cifra ponta a
> ponta. **Não use para fins ilegais.** O autor não se responsabiliza pelo uso
> indevido. O app não promete anonimato; os limites reais estão em
> [`SECURITY.md`](SECURITY.md).

## O que o app faz

- **Identidade local estável** — fingerprint `blake3(pubkey)[..12]`, imutável,
  que sobrevive a reinícios e troca de dispositivo. A chave privada fica no
  keyring do SO ou num cofre com senha (Argon2id + ChaCha20Poly1305).
- **P2P direto pela internet** — TCP autenticado, UPnP/NAT-PMP, STUN, hole
  punching, DHT mainline e relay próprio. Na LAN, UDP broadcast + mDNS.
- **Conversas diretas e em grupo** — mensagens assinadas, ACK de entrega, outbox
  persistente (`pendente → enviando → enviado → entregue`) e sincronização na
  reconexão.
- **Amigos e servidores** — pedido de amizade, convite assinado com expiração,
  canais de texto e voz, categorias, cargos, permissões, bots e moderação. Tudo
  validado no core, não na interface.
- **Chamadas de voz e vídeo** — WebRTC no Windows, macOS e Android. No Linux
  desktop, mídia nativa em Rust (`webrtc-rs` + Opus + cpal + AEC), porque o
  WebKitGTK não expõe `RTCPeerConnection`. O contrato SDP/ICE é o mesmo, então
  Linux conversa com as outras plataformas.
- **Compartilhamento de tela** — `getDisplayMedia` no Windows/WebView2 e captura
  nativa no Linux (X11). Wayland depende do portal ScreenCast; Android não
  oferece captura de tela.
- **Arquivos em swarm** — blocos de 256 KiB, hash blake3, retomada por bitmap e
  todos os peers que baixaram passam a semear.
- **Privacidade com quatro modos** — Sem segurança, Seguro (E2E), Seguro + (um
  proxy) e Tor. Os dois últimos usam SOCKS5 fail-closed: sem fallback direto,
  inbound recusado e descoberta desligada. O comprimento do circuito Tor é do
  daemon local; o app não controla nem verifica os saltos.
- **Atualização verificável** — o GitHub Releases distribui; um manifesto
  binário assinado 2-de-3 diz o que pode ser instalado. Sem manifesto válido, o
  app não oferece atualização.
- **Estados honestos** — `CONECTADO / CONECTANDO / RECONECTANDO / OFFLINE` e o
  estado real de cada mensagem. Nada de spinner eterno ou “conectado” sem mídia.

O modo navegador (`npm run dev`) é **honestamente local**: identidade ed25519 e
mensagens entre abas via `BroadcastChannel`, mas o estado de rede mostra
`DISCONNECTED` de verdade. Para a rede P2P, use o app nativo.

## Arquitetura em uma tela

```
┌─ React 18 + TypeScript ──────────────────────────────────────┐
│  ThemeShell (desktop) · MobileShell · markdown · ícones       │
└──────────────────────────┬───────────────────────────────────┘
                           ▼
┌─ Tauri 2 ────────────────────────────────────────────────────┐
│  comandos IPC · keyring do SO · cofre com senha (Argon2id)   │
└──────────────────────────┬───────────────────────────────────┘
                           ▼
┌─ distorrent-core (Rust puro, sem UI) ────────────────────────┐
│  identidade · protocolo · SQLite · DHT · relay · STUN        │
│  túnel virtual · voz nativa (Linux) · criptografia           │
└──────────────────────────────────────────────────────────────┘
```

Detalhes de camadas, dependências e decisões em
[`ARCHITECTURE.md`](ARCHITECTURE.md). O fio e o storage estão em
[`PROTOCOL.md`](PROTOCOL.md).

## Requisitos

| Ferramenta | Versão | Para quê |
|---|---|---|
| **Node.js** | 20+ | build do frontend, Vite, testes |
| **Rust** | 1.77+ | `distorrent-core`, `src-tauri`, `host` |
| **Linux** | Ubuntu 24.04+ (recomendado) | WebKitGTK 4.1 |
| **Android SDK + NDK** | opcional | só para build Android |

Dependências de sistema no Linux (Debian/Ubuntu):

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libjavascriptcoregtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libasound2-dev pkg-config cmake build-essential
```

No macOS: `xcode-select --install`. No Windows: Rust via `rustup` e WebView2
(o instalador baixa o runtime).

## Rodar

```bash
git clone <url-do-repo> distorrent
cd distorrent
npm install
```

Não existe `.env` obrigatório: o app funciona em LAN e offline sem nenhum.

### Navegador (desenvolvimento de UI)

```bash
npm run dev        # http://localhost:5173
```

### App nativo (motor P2P real)

```bash
npm run tauri:dev
```

### Android

```bash
cp .cargo/config.toml.example .cargo/config.toml
# edite os caminhos do NDK no .cargo/config.toml
npx tauri android init      # só na primeira vez
npx tauri android build --apk --target aarch64
```

Para assinar, exporte as credenciais do **seu** keystore (nunca versione):

```bash
export TAURI_ANDROID_KEYSTORE_PATH="$HOME/caminho/para/seu-keystore.jks"
export TAURI_ANDROID_KEYSTORE_PASSWORD='sua-senha'
export TAURI_ANDROID_KEY_ALIAS='alias'
export TAURI_ANDROID_KEY_PASSWORD='sua-senha'
```

O script `scripts/build-android.ps1` automatiza o build e copia o APK para
`dist-release/`. `.gitignore` bloqueia `*.jks`, `*.keystore` e
`android-keystore/`.

## Build e instaladores

```bash
npm run build          # typecheck + bundle do frontend em dist/
npm run tauri:build    # bundles da plataforma em src-tauri/target/release/bundle/
```

No Windows o instalador de release é feito com Inno Setup por
`scripts/build-installer.ps1 -Scan`. O `-Scan` aplica Mark-of-the-Web e roda o
Defender; exit diferente de 0 significa **não publicar**. Instaladores não são
versionados.

## Configuração

Todas as variáveis são opcionais. A lista comentada está em
[`.env.example`](.env.example).

| Variável | Padrão | Efeito |
|---|---|---|
| `DISTORRENT_BOOTSTRAP_URL` | *(vazio)* | Tracker HTTP. Aceita lista separada por vírgula; sem ela, announce e lookup por tracker ficam desligados |
| `DISTORRENT_PROXY_ADDR` | `127.0.0.1:1080` | SOCKS5 do modo “Seguro +” |
| `DISTORRENT_TOR_ADDR` | `127.0.0.1:9050` | SOCKS5 do daemon Tor |
| `DISTORRENT_PORT` | aleatória | Porta TCP de escuta |
| `DISTORRENT_DISCOVERY_BROADCASTS` | — | Broadcasts extras de discovery (VPN/ZeroTier/Tailscale) |
| `DISTORRENT_DHT` | `1` no app | Liga o DHT mainline |
| `DISTORRENT_NO_RELAY` / `_NO_TUNNEL` / `_NO_ANNOUNCE` / `_NO_DHT` | `0` | Kill-switches de cada peça |
| `DISTORRENT_NO_NATIVE_VOICE` | `0` | Força o WebRTC da WebView no lugar da voz nativa |
| `VITE_DISTORRENT_MAX_FILE_MB` | `512000` | Teto de tamanho por arquivo no swarm (500 GiB) |
| `RUST_LOG` | `info` | Filtro de log |

## Testes

```bash
npm run typecheck        # tsc
npm run lint             # eslint
npm run test:unit        # node:test
npm run build            # typecheck + vite build
npm run test:rust        # distorrent-core: unitários + integração + E2E
npm run test:rust:clippy # clippy com -D warnings
npm run test:e2e         # Playwright (requer browsers instalados)
```

Os testes Rust incluem dois usuários completos através de um proxy TCP que
simula redes distintas: amizade, DM, grupo, comunidade com convite assinado,
canais, cargos, kick, queda de rede e reconexão.

Testes que abrem portas fixas podem colidir em `51413` quando rodam em paralelo.
É limitação do harness, não do produto.

## Estrutura

```
.
├── src/                  Frontend React (ThemeShell desktop + MobileShell)
│   ├── services/         browser (BroadcastChannel) | tauri (invoke)
│   ├── designs/          Shell desktop
│   ├── mobile/           Shell mobile
│   ├── components/       social/ · server/ · vault/ · security/
│   ├── app/              Hooks que ligam UI ↔ services
│   ├── core/             crypto, sanitização, nomes, storage driver
│   └── shared/           UI compartilhada, markdown, ícones
│
├── distorrent-core/      MOTOR RUST PURO (sem UI, sem Tauri)
│   ├── src/              identity, protocol, storage, vault, stormvault,
│   │                     names, antispam, moderation, social, bots
│   │   └── net/          engine, transport, discovery, mdns, stun, natpmp,
│   │                     dht, relay, peer_relay, vtunnel, socks5, media_*
│   └── tests/            integração e E2E
│
├── src-tauri/            Casca Tauri 2 (commands IPC, keyring, cofre)
├── host/                 Community Host headless (tracker bootstrap)
├── aec-probe/            Sonda do cancelamento de eco
├── tests/                Testes unitários (node:test)
├── e2e/                  Testes Playwright
└── docs/                 Especificações que não cabem nos docs principais
```

## Problemas comuns

- **`webkit2gtk-4.1` não encontrado** — instale as dependências da seção
  Requisitos; não use `libwebkit2gtk-4.0`.
- **Android reclama do linker** — o caminho do NDK em `.cargo/config.toml` está
  errado ou o `cargo-ndk` não está instalado.
- **Modo navegador mostra `DISCONNECTED`** — é o comportamento correto; não há
  motor P2P na WebView do navegador.
- **Dois apps na mesma máquina não se veem** — a porta TCP padrão é aleatória;
  defina `DISTORRENT_PORT` diferente para cada instância e adicione o endereço
  manualmente.
- **`51413` em uso durante os testes** — rode as suítes de rede em série.

## Segurança e limites

As garantias são exatamente estas: pseudonimidade por chave, conteúdo cifrado
de ponta a ponta e transporte opcionalmente roteado por Tor/SOCKS5. **Não há
anonimato de rede.** O IP é visível para o peer direto; o relay vê metadados de
sessão; a mídia WebRTC não passa pelo SOCKS5 do app.

O que não está resolvido, com o motivo, está em [`SECURITY.md`](SECURITY.md):
limitações do Android, atestação de hardware ausente, confiança de release,
cofre portátil e falso positivo do Defender.

## Propósito e uso responsável

O DisTorrent é um **projeto educacional**. Ele existe para tornar concreto o
funcionamento de uma rede P2P: como uma identidade pode ser só um par de chaves,
como dois computadores atrás de NAT se encontram, como um DHT descobre peers e
como uma conversa pode ser cifrada sem servidor no meio.

**O que ele não é:** não é uma ferramenta para burlar lei, distribuir conteúdo
ilegal, assediar pessoas ou contornar controle parental/empresarial. O projeto
também não promete anonimato — o [`SECURITY.md`](SECURITY.md) lista, sem
maquiagem, o que vaza (o relay vê metadados de sessão, o IP aparece para o peer
direto, e por aí vai).

**Uso esperado:** aprender, ensinar, experimentar em laboratório, conversar com
quem você conhece.

**Responsabilidade:** o software é distribuído sob a licença MIT, *como está*,
sem garantia. Quem instala e usa é o único responsável pelo que faz com ele e
pelo conteúdo que transmite. O autor não se responsabiliza por uso indevido.

Se você encontrou uma falha de segurança, o caminho é
[`SECURITY.md`](SECURITY.md) — não abra issue pública com detalhes.

## Documentação

| Documento | Conteúdo |
|---|---|
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Camadas, stack, módulos, serviços auxiliares e design system |
| [`PROTOCOL.md`](PROTOCOL.md) | Handshake, frames, storage, comunidades, arquivos e swarm |
| [`SECURITY.md`](SECURITY.md) | Garantias, modelo de ameaça, anti-spam, moderação e limites |
| [`docs/MEDIA.md`](docs/MEDIA.md) | Voz, vídeo, compartilhamento de tela e AEC |
| [`docs/RELEASE_TRUST.md`](docs/RELEASE_TRUST.md) | Manifesto assinado, updater, rotação de chaves e Defender |
| [`docs/STORMVAULT.md`](docs/STORMVAULT.md) | Formato do cofre portátil e migração de conta |
| [`docs/bots.md`](docs/bots.md) | Referência de bots, schema v3, ponte local e permissões |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Regras do projeto, fluxo de PR e assinatura de release |

## Como contribuir

1. Fork + branch `feat/...` ou `fix/...`.
2. Antes do PR:

   ```bash
   npm run typecheck && npm run lint && npm run test:unit && npm run build
   cd distorrent-core && cargo test && cargo clippy --all-targets -- -D warnings
   ```

3. Descreva o que é **real** no que você fez e o que ainda não é.

As regras de arquitetura, design congelado, autorização no core e criptografia
de biblioteca estão em [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Licença

[MIT](LICENSE). O software é distribuído *como está*, sem garantia. Quem instala
e usa é o único responsável pelo que faz com ele e pelo conteúdo que transmite.
