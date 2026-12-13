# Voz, vídeo e compartilhamento de tela

Este documento descreve o caminho de mídia implementado, plataforma por
plataforma, e o cancelamento de eco da voz nativa Linux.

## 1. Um caminho de entrada

Canal de **voz** e canal de **vídeo** entram pela mesma função:
`CallManager.joinVoice(communityId, channelId)`. A diferença é o `kind`:

- `voice` → áudio apenas; a câmera é ligada depois pelo botão da chamada;
- `video` → câmera tentada na entrada (`getUserMedia` com vídeo), com fallback
  para só áudio se a câmera falhar.

Ao entrar:

1. `detectNativeVoice(true)` decide entre mídia nativa (Linux) e WebRTC da
   WebView.
2. `services.voiceJoin(cid, ch)` grava a presença em `voice_states` e manda
   `VoiceJoin` para os membros com sessão online.
3. O roster nasce de `voiceStates`, não da lista de membros: quem não está no
   canal não vira quadrado.
4. Cada peer recebe um `RTCPeerConnection` (ou uma sessão nativa) e a malha é
   completa: cada um fala com todos.

## 2. Quem oferece a mídia

A regra do par é: **o fingerprint maior oferece**. Isso evita offer contra offer
quando dois entram no mesmo instante. Vale para o `voice_join`, para o
`VoiceJoin` recebido e para o `VoiceState` recebido.

Exceção: em `enterRoom` (entrar numa sala de grupo já no ar), **os dois lados
oferecem**. A offer do host pode se perder no caminho e, sem isso, a sala fica em
“Conectando…” para sempre. O glare é resolvido por polite/impolite
(`callRepair.ts`).

## 3. Quem aparece na chamada

`call_participant_added` é aviso de roster, não convite. Só entra no roster quem
provou presença por mídia (`markJoined` no `onTrack`/answer) ou já estava lá.
Convidados não são pré-semeados: quem nunca aceitou não aparece na chamada.

## 4. Quanto tempo a chamada dura

| Situação | Regra |
|---|---|
| Canal de servidor (`voice-*`) | dura até o último sair; sozinho espera |
| Grupo (qualquer tamanho) | dura até o último sair |
| DM 1:1 | encerra quando o outro sai |

Grupo de duas pessoas precisa passar `{ group: true }` no `callManager.start`;
sem isso cai na regra de 1:1 e quem sai encerra a chamada para o outro.

## 5. Câmera e troca de dispositivo

Um caminho só, `trocarFeedDeCamera`, usado pelo botão de inverter, pelo seletor
de aparelho e pelo pedido da câmera:

- **Windows:** solta a câmera antiga antes de abrir a nova. Webcam é exclusiva;
  abrir as duas dá `NotReadableError`.
- **Celular:** abre a nova antes de soltar a antiga (frontal e traseira são
  devices distintos) e a troca é ao vivo, sem reiniciar a chamada.
- `getLocalMedia({ video: {} })` deixa a preferência inteira (device,
  `facingMode`, qualidade, FPS) ser mesclada. Montar constraints à mão esquecia
  o `facingMode`.
- Se a nova falha, a preferência volta **antes** de reabrir a anterior; senão o
  retry pede de novo a câmera que acabou de falhar.
- No Android/iOS o botão de inverter não depende de `enumerateDevices`
  (`shouldShowCameraFlip`): antes da permissão o WebView devolve um único
  `videoinput`.

## 6. M-line de vídeo

Cada par WebRTC recebe `audio` e `video recvonly` de propósito: uma chamada de
voz precisa **receber** vídeo de quem liga a câmera. Ao entrar com câmera já
ligada, `attachLocalStreamToPC` reusa a m-line existente (`replaceTrack` +
`sendrecv`) em vez de criar uma segunda. A renegociação insiste 3×
(`enviarOfferComRetry`), porque numa sala de servidor vários pares disputam a
mesma fila.

## 7. Caminho de mídia por plataforma

| Plataforma | Captura/encode | Observação |
|---|---|---|
| Windows / macOS | WebRTC da WebView (WebView2 / WKWebView) | `RTCPeerConnection` do engine |
| Android | WebView, se expuser WebRTC | sem captura de tela; câmera/mic dependem do WebView |
| Linux desktop | nativa em Rust (`media_voice.rs`) | WebKitGTK do Ubuntu não tem `RTCPeerConnection` |

No Linux, `create_offer` bloqueia esperando SDP + ICE. Isso roda em
`spawn_blocking`, fora da task que lê a sessão do peer; sem isso, vários peers
entrando travavam a interface.

## 8. Semeadura e reparo da malha

| Mecanismo | Efeito |
|---|---|
| `reannounce_voice_channels` (15 s) | `VoiceJoin` + `VoiceState` para quem está online |
| `flush_voice_state_to(peer)` | manda o estado para quem acabou de subir |
| `announceSelfToRoom` | apresenta o novo aos demais |
| `startMeshRepair` | repara pares que ficaram de fora |
| `attachMissingLocalTracks` | anexa trilha que subiu depois da oferta |

## 9. Salas anunciadas (grupo e DM)

O anúncio (`SecureFrame::CallRoom`) é o que faz o botão **Entrar** aparecer:

- **Sair tira você da lista**, mesmo sem ser o host: `leave_room` não retorna
  cedo quando `host_fp != eu`, então a própria entrada não fica presa.
- **Se o host sai, o comando passa** para quem ficou (`Rooms::remove_member`).
  Sem isso ninguém renova o TTL de 35 s e a sala morre com gente dentro.
- **O último a sair fecha** a sala (evento `closed` + frame `closed`).
- `closed` é aceito do host ou de quem está na lista: os dois lados podem ter
  aberto a mesma sala se achando host.

## 10. Compartilhamento de tela

| Plataforma | Como | Limite honesto |
|---|---|---|
| Windows | `getDisplayMedia` no WebView2 | áudio do sistema depende do seletor e do handler de permissões |
| Linux X11 | captura nativa (`media_voice`/`media_video`) | áudio do sistema indisponível no caminho nativo |
| Wayland | portal ScreenCast/PipeWire | sem sessão persistente, FPS e re-prompt são limitados; portal negado gera mensagem honesta |
| Android | não oferece | não há ponte `MediaProjection` neste build |

A resolução é definida uma única vez na captura (`screenConstraints`); o encoder
não aplica `scaleResolutionDownBy` de novo. `fpsOf('auto')` não impõe teto de 60.

## 12. Cancelamento de eco e ruído (Linux nativo)

Implementado em `distorrent-core/src/net/media_dsp.rs` e ligado ao pipeline em
`media_voice.rs`, no mesmo gate de plataforma da voz nativa.

### 11.1 Biblioteca

O crate `speexdsp` da crates.io expõe só o resampler, e `speexdsp-sys` exige
headers + `pkg-config` + `bindgen`. Foi usado **`aec-rs` → `aec-rs-sys`**, que
embute o código C do speexdsp e compila com `cmake`, sem dependência de sistema
ou root. Ele traz `speex_echo.h` e `speex_preprocess.h`.

A API real é:

```c
SpeexEchoState *speex_echo_state_init(int frame_size, int filter_length);
void speex_echo_cancellation(SpeexEchoState*, const spx_int16_t *rec,
                             const spx_int16_t *play, spx_int16_t *out);
```

`filter_length` é em **amostras**, não milissegundos; não existe
`tail_length_ms`. `rec` é o microfone e `play` é a referência do alto-falante.

Configuração: 48 kHz, 960 amostras por quadro (20 ms) e filtro de 200 ms
(9600 amostras), dentro da faixa recomendada de 100–500 ms.

### 11.2 Sinal de referência

A referência vem do callback de playout (`open_speaker`) com exatamente os
samples escritos no device, capturados depois do downmix e do resample para a
taxa do hardware — é esse o sinal que a sala ouve. Um `RefRing` de ~1,3 s com
descarte do mais antigo absorve o jitter entre os streams sem aumentar a
latência.

### 11.3 Por que não apaga a voz real

Um AEC com referência errada é pior que nenhum: o filtro adaptativo aprende a
prever a voz local e a apaga. Três garantias:

1. **Só liga com alto-falante.** Sem `has_speaker()`, o `EchoCanceller` é
   pass-through (fone não tem eco acústico).
2. **Sem referência, o microfone fica intacto.** `process()` devolve `mic`, não
   silêncio.
3. **Referência morta descarta o filtro.** Após `STALE_LIMIT` (10 quadros ≈
   200 ms), o estado adaptativo é jogado fora, para um estado divergido não
   overdeletar a voz quando o playout volta.

### 11.4 Medições

O harness é `aec-probe/`, um crate que faz `#[path]` do arquivo de produção — não
é cópia; o número medido é o do módulo que entra no binário. Com filtro
convergido (janela 3–10 s):

| Cenário | Sem AEC | Com AEC | ERLE | Correlação com eco |
|---|---|---|---|---|
| caixa de som (12 ms, 0,35) | −39,52 dBFS | −49,61 dBFS | **10,09 dB** | 0,967 → 0,003 |
| caixa + sala (25 ms, 0,50) | −36,59 dBFS | −48,91 dBFS | **12,32 dB** | 0,979 → 0,011 |
| fone/mesa (6 ms, 0,20) | −44,09 dBFS | −56,42 dBFS | **12,34 dB** | 0,952 → ~0,000 |

Custo de CPU: 0,538 ms por quadro de 20 ms (2,7 % do deadline). O AEC não
adiciona latência: `process()` é síncrono entre a recepção do frame e o encode,
e o loop continua ancorado no relógio de captura. A medição ponta a ponta
(84–93 ms) exige microfone e alto-falante reais e não foi refeita neste
ambiente.

**Ressalva:** ERLE de 10–12 dB cai para ~0 dB em double-talk, limitação
conhecida do MDF. Números de 43 dB obtidos com sinal harmônico eram artefato do
teste. Falta validação com hardware real.

### 11.5 Supressão de ruído

`DEFAULT_NS = false`. O preprocessor do speexdsp, ligado, não preserva a forma
de onda da voz local (correlação 0,98 → 0,005 sem eco). A energia cai apenas
3,65 dB, e o filterbank muda fase, então correlação não é medida confiável de
inteligibilidade. Com uma métrica inconsistente, o recurso fica desligado por
padrão; o gancho existe (`EchoCanceller::new_opts(..., ns)`).

## 13. Diagnóstico

`CallDiagnostics` mostra, por peer: estado ICE, rota (LAN/STUN/TURN), RTT,
jitter, perda, FPS e codec. “Conectado” sem trilha de mídia é reportado como
conectado-sem-mídia, não como sucesso.

## 13. Limites

- **Mesh completo:** N participantes = N−1 fluxos por pessoa. Acima de ~6
  pessoas banda e CPU degradam; não há SFU.
- **Android em segundo plano:** sem foreground service a chamada pode cair.
- **Wayland:** sem portal, a captura de tela é recusada com mensagem honesta.
- **Áudio do sistema:** indisponível no caminho nativo Linux e no Android.
- **Sem fallback automático de áudio pelo túnel P2P:** se o ICE não fecha atrás de
  CGNAT simétrico duplo, o app não inventa uma rota. Em DM/grupo a chamada encerra
  com aviso; no canal de servidor o canal continua aberto e o selo diz “sem rota de
  mídia”, com ações para tentar de novo, configurar TURN ou ativar o modo
  compatibilidade **nos dois lados** (áudio pela sinalização, só voz). Dois peers
  assim só fecham mídia direta via TURN.

## 14. Como testar com dois aparelhos

1. Entre no mesmo canal de voz pelos dois.
2. Fale nos dois e confirme o áudio nos dois sentidos.
3. Ligue a câmera em um; o outro deve ver o vídeo.
4. Saia e entre de novo no mesmo canal; deve reconectar sem reiniciar o app.
5. Entre num canal que já tem gente; a interface não pode travar.
6. Compartilhe uma tela e confirme que o áudio do sistema só toca no card
   correto, uma única vez.
