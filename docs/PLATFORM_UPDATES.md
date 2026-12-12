# Atualizações automáticas por plataforma — estado real

> Documento de continuidade (DI, Parte 18). Descreve o que o código faz hoje,
> não promessas. Onde algo depende de dispositivo real ou de confirmação do
> usuário, está escrito "não verificado" ou "exige confirmação".

## Fluxo comum (todas as plataformas)

`update_check` → `update_download` → `update_apply`, em `src-tauri/src/`:

1. **Versão:** compara o núcleo `N.N.N` da tag com a versão instalada
   (`updater_version.rs`; nunca downgrade; sufixo `-pre-alpha` comparado pelo
   núcleo — regressão da 1.1.65 coberta por testes).
2. **Manifesto assinado 2-de-3:** o asset só é aceito se estiver descrito no
   `distorrent-manifest.bin` com assinatura válida de 2 chaves distintas do
   conjunto de confiança (`RELEASE_VERIFICADA`). Sem manifesto, sem chaves ou
   abaixo da época de segurança: recusa (fail-closed).
3. **Hash/tamanho:** sha256 e tamanho conferidos contra o manifesto durante o
   download (`.part` + rename atômico) e revalidados imediatamente antes de
   aplicar (`verify_before_apply`).
4. **Procedência:** a URL vem do manifesto verificado, restrita por allowlist
   de hosts e pela tag EXATA da release verificada (`url_na_tag`).

O estado "atualizado" só é comunicado após o mecanismo oficial da plataforma
confirmar a instalação; falha vira erro explícito, nunca estado falso.

## Windows (referência; completo)

- Instalador Inno (`*_x64_setup.exe`), executado em modo silencioso; com
  instalação em `Program Files`, usa `runas` (UAC) e trata recusa como erro.
- Rollback de **dados**: snapshot `stormvault` pré-atualização em
  `%APPDATA%\<app>\backups\pre-update-<versão>-<epoch>.stormvault` (mantém 5).
- Rollback de **binário**: não existe automático; a volta é reinstalando o
  instalador da versão anterior (Inno mantém o desinstalador). Documentado
  como lacuna, não prometido.

## Linux

### AppImage (automático)

- Substituição atômica do AppImage em execução (`APPIMAGE`), permissão 0755 e
  relançamento com `--atualizado`.
- **Rollback:** antes da troca, o binário anterior é guardado como
  `<AppImage>.anterior` (`preservar_anterior`). O comando
  `update_restore_previous` devolve a versão anterior ao lugar (a versão que
  falhou fica como `<AppImage>.falha`, evidência, não é apagada) e reabre o
  app. Limitação honesta: se a versão nova nem inicia, a restauração é manual —
  apagar o AppImage novo e renomear `.anterior` de volta (o app quebrado não
  consegue se auto-restaurar).
- **Não verificado em ambiente Linux real** (execução/relançamento/rollback
  rodam só com `cfg(linux)`); a lógica de backup/restauração tem testes
  unitários que rodam em qualquer plataforma.

### .deb (automático até a autorização do sistema)

- Caminho preferido: `pkexec apt-get install -y <arquivo.deb>` — o polkit pede
  a autorização do sistema (senha/admin) e o apt resolve dependências. Só
  depois do `exit 0` do apt o app relança o binário novo e encerra; nunca
  marca "atualizado" sem essa confirmação.
- Sem `pkexec`/`apt-get`, ou com a autorização negada/apt falho: abre o
  instalador gráfico (`xdg-open`) e o estado honesto é "conclusão depende do
  usuário na janela do sistema".
- **Por que não contornar:** instalar pacote em `/usr` exige privilégio de
  root por design do Debian/Ubuntu. Alternativas silenciosas (sudo sem senha,
  daemon com privilégio, escrita direta em `/usr/bin`) seriam burlar o modelo
  de segurança do SO e não foram implementadas. A confirmação polkit É o
  mecanismo oficial; com ela o fluxo é automático do download ao relançamento.
- Rollback de .deb: reinstalar o .deb da versão anterior pelo mesmo mecanismo.
  Não há marcador automático (o binário é do gerenciador de pacotes).
- **Não verificado em ambiente Linux real** (pkexec/polkit/apt não existem
  neste ambiente Windows; a chamada não pôde ser executada).

## Android

- Fluxo Rust completo (manifesto 2-de-3, hash, versão núcleo `N.N.N`, tamanho,
  época de segurança) até `update_apply`, que valida o APK e devolve
  `INSTALAR_APK_VALIDADO` — só depois da verificação.
- Ponte do frontend (lido em `src/services/updater.ts`, não editado aqui): ao
  receber o sinal, chama `plugin:updater|installApk` — ou seja, o fluxo é
  automático do "há versão nova" até a tela do instalador, sem download
  manual.
- `UpdaterPlugin.kt` (fora do escopo deste bloco, verificado por leitura):
  confere que o APK foi assinado com o MESMO certificado do app instalado,
  verifica/guia `REQUEST_INSTALL_PACKAGES`
  (`Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES` quando falta permissão) e
  abre o instalador oficial do sistema via `FileProvider`
  (`application/vnd.android.package-archive`). Permissão já declarada no
  AndroidManifest.
- **Por que não é 100% silencioso:** a política do Android exige a confirmação
  do usuário na tela do instalador do sistema para pacotes fora da loja. O app
  conduz o fluxo até essa tela e para aí — contorná-la (root, acesso a
  privilégio de instalador, download forçado) seria burlar o SO e não foi
  feito.
- **Rollback:** gerido pelo instalador do sistema (a versão anterior só é
  substituída após instalação bem-sucedida; falha de instalação mantém o app
  atual). Reverter = instalar o APK anterior da release.
- **Falta para fechar:** validação em aparelho real (nenhum dispositivo
  Android disponível neste ambiente). O caminho nativo não pôde ser executado;
  o que está verificado aqui é a existência e a coesão do fluxo por leitura de
  código + testes Rust da seleção/verificação.

## CI de release (fail-closed)

- `scripts/ci-verify-manifest.mjs`: sem `distorrent-manifest.bin` assinado
  (informado em `manifest_url`), com `verify-release.mjs` sem PASS, com asset
  fora do padrão da versão ou asset extra — nada é publicado (exit 1).
- O conjunto de confiança usado no CI é derivado do `TRUST_SET_BOOTSTRAP`
  (chaves **públicas** embutidas no repositório); nenhuma chave privada existe
  no workflow. O manifesto assinado continua sendo produzido na máquina do
  mantenedor (`scripts/release-assets.mjs`).
- Testado localmente com chaves descartáveis: caminho feliz PASS e recusas de
  manifesto ausente, asset adulterado, asset extra, assinatura abaixo do
  limiar e conjunto de confiança errado (ver relatório do bloco).
- Observação: `.github/` está gitignored nesta branch; os workflows editados
  existem apenas no disco até o dono decidir versioná-los.

## Testes (o que realmente roda)

- `cargo test --lib updater` em `src-tauri`: seleção de asset por
  plataforma/arquitetura, `mesma_versao` (núcleo N.N.N × tag), `url_na_tag`,
  allowlist de URLs, rollback do AppImage (backup, restauração, evidência
  `.falha`, caso sem binário atual) e resolução de PATH.
- Rejeição de hash inválido **no cliente** (`update_download`) e no
  `verify_before_apply` não tem teste unitário (exige `AppHandle`); a mesma
  regra é exercida no gate de release pelo `verify-release.mjs` (testado).
- Instalação real (apt/pkexec, instalador Android, relançamento AppImage):
  **não executada** — depende de dispositivo/Linux real.
