# CONTRIBUTING

> **Projeto educacional.** Contribuições são bem-vindas para estudar e ensinar
> rede P2P. O projeto não deve ser usado para fins ilegais e o autor não se
> responsabiliza pelo uso indevido. Não aceitamos mudanças cujo propósito seja
> burlar lei, ocultar abuso ou prometer anonimato que o código não entrega.

## Regra de ouro: critério "REAL"

Uma funcionalidade só está pronta quando **funciona de verdade** e tem teste. "A UI existe" não é pronto. "Está mockado" é dívida explícita no código, nunca padrão aceitável.

## Regras do projeto

1. **Design DisTorrent congelado** — não mude cores/layout/ícones em `src/designs/ThemeShell.tsx`. A UI consome dados; não produz.
2. **Nada de dados fictícios** — proibido reintroduzir mocks. Estados vazios são estados vazios.
3. **Autorização no core** — a UI nunca decide permissões; o motor valida.
4. **Crypto só de biblioteca** — ed25519-dalek/x25519-dalek/chacha20poly1305/blake3/@noble. Nenhuma primitiva própria.
5. **Sem servidor central obrigatório** — qualquer infraestrutura auxiliar deve ser explícita, opcional e documentada em [`ARCHITECTURE.md`](ARCHITECTURE.md#5-rede-e-serviços-auxiliares).
6. **Privacidade em logs** — nunca logar chaves privadas, corpos de mensagem ou segredos de sessão.

## Assinatura de release (mantenedor)

A assinatura do manifesto e a publicação de releases são feitas pelo
**mantenedor do repositório**. Contribuidores externos não assinam nem publicam
releases.

- **2-de-3 é obrigatório.** Duas chaves distintas; nunca use as três.
- `verify-release.mjs` precisa dar `PASS` (exit != 0 = não publique).
- Chaves privadas ficam fora do repositório e **nunca** entram nele, no
  instalador ou em log.
- Republicar a mesma tag exige apagar os assets antigos antes, senão ficam
  dois arquivos com o mesmo nome.

**Bug histórico (corrigido na 1.1.65):** o cliente comparava a versão do
manifesto com a tag por **igualdade exata**. Como o manifesto declara
`1.1.65-pre-alpha` e a tag é `v1.1.65`, **toda** release era recusada como
"divergência de versão" e nenhum auto-update funcionou. A comparação correta é
pelo núcleo `N.N.N` (`mesma_versao`, em `src-tauri/src/updater_version.rs`).
Nunca volte para igualdade exata.

## Fluxo

1. Fork + branch `feat/...` ou `fix/...`
2. Rode **antes** do PR:
   ```bash
   cd distorrent-core && cargo test && cargo clippy --all-targets -- -D warnings
   npm run typecheck && npm run lint && npm run test:unit && npm run build
   ```
3. PR descrevendo: o que é REAL no que você fez, e o que ainda não é (se houver).
4. Commits no estilo `tipo(escopo): resumo` (ex.: `fix(core): timeout de heartbeat`).

## Estrutura

- `distorrent-core/` — motor Rust (identidade, storage, rede). Sem dependência de UI.
- `src-tauri/` — casca Tauri (commands + eventos).
- `src/` — UI React DisTorrent (services → hooks → ThemeShell).
- `host/` — Community Host headless (tracker/bootstrap).

Novas features de rede/protocolo entram em `PROTOCOL.md` antes do código.
