# Conexão direta primeiro, relay como fallback

Este documento descreve a política de rota implementada no motor
(`distorrent-core/src/net/engine/adaptive_route.rs`) e os limites reais de NAT,
relay e modo somente direto. Ele não promete ganho de velocidade: descreve o que
o código mede, o que decide e o que ainda não está ligado na interface.

## 1. Ordem da decisão

A política vive em `decide_direct_first` e é alimentada apenas por dados
observados pelo próprio nó (`adaptive_route_input`):

1. privacidade `proxy`/`full` exige trânsito — só rotas relayadas/anônimas;
2. relay desligado ou sem backend — apenas rota direta;
3. sessão direta online — relay não é aberto;
4. sessão via relay online e direto ausente — mantém o que funciona e segue
   tentando o direto em segundo plano;
5. par local (`Loopback`/`Lan`) — relay não é usado como fallback;
6. sem endpoint direto conhecido (nem endereço, nem anúncio, nem link) — o
   relay é a única rota endereçável;
7. falhas diretas persistentes (3 falhas em janela de 15 s) — relay liberado;
8. falhas abaixo do limiar — continua no direto;
9. sem falhas — direto primeiro.

Constantes: `DIRECT_FALLBACK_MIN_FAILURES = 3` e
`RELAY_FALLBACK_MIN_STALL_MS = 15_000`. O diagnóstico de "sem porta TCP aberta"
continua exigindo 8 falhas em 20 s (`direct_unreachable`), mas o fallback de rota
pode começar antes.

`adaptive_route_pick` monta a lista de candidatas já filtrada pela decisão:
rota proibida nem entra na pontuação. `relay_fallback_ready(peer_fp)` expõe se
abrir relay é permitido naquele instante; `adaptive_route_report(peer_fp)`
devolve entrada, decisão e rota escolhida para diagnóstico (ainda sem ligação na
UI).

## 2. Classificação do endpoint

`classify_ip`/`classify_endpoint` separam:

- `Unknown`: sem endereço ou porta 0 (não há o que discar);
- `Loopback`: mesmo host;
- `Lan`: RFC1918, link-local (`169.254.0.0/16`, `fe80::/10`) e ULA IPv6
  (`fc00::/7`); IPv4 mapeado em IPv6 é desclassificado para a família real;
- `Cgnat`: `100.64.0.0/10` (faixa compartilhada do provedor);
- `Public`: roteável na internet.

A classificação não confia em nada declarado pelo par: usa o último endereço que
o próprio store registrou (discovery, handshake, conexão manual).

## 3. Limites honestos de NAT/CGNAT

- **CGNAT (`100.64.0.0/10`)**: não há mapeamento de porta utilizável. O TCP
  simultâneo depende de porta externa pública (UPnP/NAT-PMP) que o CGNAT não
  oferece; o STUN mede porta UDP e não serve para mapear TCP. Sem IPv6 ou relay,
  dois pares atrás de CGNAT não se conectam direto.
- **NAT simétrico**: o mapeamento muda por destino; hole punching só funciona em
  condições específicas. O caminho implementado usa `spawn_punch_upgrade` com
  endereço externo TCP conhecido; sem isso, o relay permanece.
- **UPnP/NAT-PMP** podem falhar por roteador, CGNAT ou permissão; o `nat_source`
  em `net_diag` diz qual mecanismo respondeu, não garante que o mapeamento dure.
- **IPv6**: quando ambos têm endereço global, o direto tende a funcionar; não há
  preferência explícita de família nem Happy Eyeballs neste código.
- **Somente direto**: com relay desligado, pares sem rota direta ficam
  inalcançáveis — é o comportamento correto e deve aparecer como tal, não como
  "conectando" eterno.
- Medições públicas de hole punching (DCUtR) mostram sucesso alto em NAT
  cone e bem menor em NAT simétrico; relay/TURN continuam necessários.

## 4. Relay no caminho de dados

O relay do motor transporta os frames da sessão (mensagens, presença, sinalização
de chamada) por MQTT ou por outro par (`PeerRelayBackend`). Ele não carrega áudio
ou vídeo: a mídia usa WebRTC/TURN e é configurada em outro caminho
(`relayMode.ts`/`callManager.ts`).

- Frame maior que `RELAY_CHUNK_B64` (3000 caracteres base64) é dividido em
  chunks e remontado pelo `Reassembler`.
- Cada publicação MQTT usa QoS 1 com timeout de 10 s; um broker lento atrasa a
  fila daquela sessão. O polling do relay ocorre a cada ~1 s.
- O `msg_id` agora carrega uma tag aleatória por sessão de relay. Antes ele
  recomeçava em `1` a cada reconexão, e chunks atrasados da sessão antiga podiam
  se misturar aos da nova, corrompendo um frame.
- O `Reassembler` recomeça um slot quando chega um chunk com o mesmo `msg_id` e
  `total` diferente, em vez de travar para sempre naquele identificador.
- Downloads grandes por relay são lentos por construção (publicação por chunk,
  polling). O caminho de arquivos deve preferir direto; o relay é fallback de
  conectividade, não de throughput.

## 5. Modo somente direto e privacidade

- `set_relay_mode("direct")` desliga broker e peer relay; sessões relayadas são
  encerradas e os pares são cutucados a tentar o direto. Com privacidade
  `proxy`/`full` o modo é recusado, porque o anonimato depende do relay.
- `relay_is_disabled`, `peer_relay_enabled` e `relay_allowed` são as portas de
  entrada reais; a política não contorna nenhuma delas.
- **Metadados do relay MQTT (pendência de privacidade)**: o envelope clássico
  carrega `from`/`to` em claro e o tópico é `distorrent_r_<fingerprint>`, então o
  broker vê fingerprints. O peer relay já usa envelope opaco. Tornar o MQTT
  opaco exige envelope versionado com tag de roteamento (para não transmitir um
  frame a todas as sessões), leitura dupla durante a migração e rate limit — não
  foi feito nesta rodada para não quebrar interop nem a entrega de mensagens.
  Está registrado como pedido no quadro da equipe.

## 6. Diagnóstico disponível

- `peer_endpoint_class(fp)`: classe do último endpoint conhecido;
- `adaptive_route_input(fp)`: fatos usados na decisão;
- `direct_first_decision(fp)`: fase e permissões (direto/relay);
- `relay_fallback_ready(fp)`: atalho para saber se abrir relay é permitido;
- `adaptive_route_report(fp)`: retrato completo, incluindo rota escolhida;
- `peer_diag(fp)`: tentativas, erros e horários de sucesso direto/relay;
- `net_diag()`: origem do NAT, STUN e DHT;
- `relay_stats()`/`relay_diagnostics()`: publicações, polls e saúde das pernas.

Ainda não há contador de bytes relayados, taxa direto-vs-relay, tipo de NAT
(RFC 5780) nem taxa de sucesso de punch expostos por peer. Isso é
instrumentação futura, não medição existente.

## 7. O que ainda não está ligado

- O runtime aplica a versão conservadora: `peer_is_local` bloqueia relay para
  par LAN/Loopback, mas para os demais mantém o fallback ansioso (janela direta
  de 6 s). A política completa (`relay_fallback_ready`, 3 falhas/15 s) só vale no
  caminho adaptativo (`request_peer_path`).
- A UI ainda não mostra a fase da política (`RoutePhase`) nem o motivo da rota.
- Não há cooldown por falha de relay no `PeerDiagInfo`; quem segura a repetição é
  o backoff de `connect_relay_and_maintain` (até 10 s).
- Não há migração dual-stack/Happy Eyeballs nem PCP/mapeamento UDP.

## 8. Testes

Testes unitários em `adaptive_route_tests.rs` cobrem classificação (LAN, CGNAT,
loopback, IPv6 mapeado, porta 0), ausência de relay sem falha, limiar de falhas,
par local, modo somente direto, privacidade fail-closed, sessão direta online,
relay ativo, ausência de endpoint e integração com store/links reais do motor.

Testes de relay em `relay.rs` cobrem roundtrip multi-chunk, remontagem fora de
ordem, rejeição de lixo e recomeço de slot quando o `msg_id` se repete com outro
`total`. Testes de integração existentes: `direct_norelay_traffic`,
`direct_announce_e2e`, `relay_e2e`, `relay_adverse` e `call_signaling_e2e`.
