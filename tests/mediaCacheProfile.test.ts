import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const swarm = readFileSync('src/services/fileSwarm.ts', 'utf8')
const rules = readFileSync('src/services/fileRules.ts', 'utf8')
const theme = readFileSync('src/designs/ThemeShell.tsx', 'utf8')
const mobile = readFileSync('src/mobile/MobileShell.tsx', 'utf8')
const stickerCard = readFileSync('src/components/social/StickerCard.tsx', 'utf8')
const cache = readFileSync('distorrent-core/src/cache.rs', 'utf8')
const lib = readFileSync('src-tauri/src/lib.rs', 'utf8')

test('mídia vai para o cache, mas só depois de ação explícita do usuário', () => {
  assert.match(rules, /MEDIA_CACHE_IMAGE_MAX = 7 \* 1024 \* 1024/, 'imagem até 7 MB')
  assert.match(rules, /MEDIA_CACHE_VIDEO_MAX = 250 \* 1024 \* 1024/, 'vídeo até 250 MB')
  assert.match(rules, /shouldCacheMedia/, 'existe a regra de limite')
  // DI 7.3: nada de prévia automática ao anunciar ou montar a lista.
  assert.doesNotMatch(theme, /shouldAutoFetchMedia/, 'desktop não usa mais regra automática')
  assert.doesNotMatch(mobile, /shouldAutoFetchMedia/, 'celular não usa mais regra automática')
  assert.match(theme, /const requestPreview = useCallback/, 'desktop exige clique')
  assert.match(mobile, /const requestPreview = useCallback/, 'celular exige clique')
  // E o bloco recebido durante a ação explícita vai para o cache.
  assert.match(swarm, /services\.cachePut\(spoolKey\(file_id, index\)/, 'grava no cache')
})

test('vídeo acima de 40 MB não monta prévia nem baixa sozinho', () => {
  assert.match(rules, /shouldFetchPreview/, 'a regra separa cache de montagem da prévia')
  assert.match(swarm, /if \(!shouldFetchPreview\(sf\.name, sf\.size\)\)/, 'prepareMedia recusa antes da transferência')
  assert.doesNotMatch(swarm, /mediaAutoFetchCap\(sf\.name\) && !sf\.onDisk/, 'não marca spool fingindo que haverá blob')
  assert.doesNotMatch(theme, /if \(!shouldFetchPreview\(sf\.name, sf\.size\)\) continue/, 'desktop não busca em loop')
  assert.doesNotMatch(mobile, /if \(!shouldFetchPreview\(sf\.name, sf\.size\)\) continue/, 'celular não busca em loop')
})

test('acima do limite NÃO baixa sozinho: só com clique', () => {
  assert.match(
    swarm,
    /if \(!shouldFetchPreview\(sf\.name, sf\.size\)\) \{\s*throw new Error\(`mídia de \$\{Math\.round\(sf\.size \/ \(1024 \* 1024\)\)\}MB acima do limite de prévia — use Baixar`\)/,
    'acima do limite pede ação do usuário',
  )
  assert.match(theme, /onPreview=\{sf \? \(\) => requestPreview\(sf\) : undefined\}/, 'desktop liga o botão de prévia')
  assert.match(mobile, /onPreview=/, 'celular liga o botão de prévia')
  assert.doesNotMatch(mobile, /file_announce[\s\S]{0,500}prepareMedia/, 'anúncio não dispara download')
})

test('figurinha carrega sozinha ao entrar na tela e reusa o cache', () => {
  assert.match(stickerCard, /const \[visible, setVisible\] = useState\(false\)/, 'estado de visibilidade')
  assert.match(stickerCard, /IntersectionObserver/, 'só busca quando a figurinha aparece')
  assert.match(
    stickerCard,
    /if \(imageUrl \|\| urlRef\.current \|\| !visible\) return/,
    'blob já pronto não baixa de novo',
  )
  assert.match(stickerCard, /loadStickerSwarmBlob\(meta\.image/, 'busca pelo cache/swarm')
  assert.match(stickerCard, /Tentar de novo/, 'erro oferece nova tentativa')
})

test('cache cresce GRADUALMENTE com o uso, com teto máximo', () => {
  assert.match(cache, /GROW_START_BYTES: u64 = 512 \* 1024 \* 1024/, 'começa em 512 MB')
  assert.match(cache, /GROW_STEP_BYTES: u64 = 512 \* 1024 \* 1024/, 'sobe de 512 em 512')
  assert.match(cache, /GROW_MAX_BYTES: u64 = 8 \* 1024 \* 1024 \* 1024/, 'teto de 8 GB')
  assert.match(cache, /pub fn cap_para_uso/, 'função pura de degrau')
  assert.match(cache, /fn grow_if_needed/, 'cresce antes de podar')
  assert.match(cache, /if !deve_crescer\(self\.autogrow/, 'teto fixo não cresce')
  // O app usa o modo crescente no boot.
  assert.match(lib, /DiskLru::open_growing/, 'boot usa open_growing')
})

test('TTL de 7 dias continua valendo junto do crescimento', () => {
  assert.match(cache, /DEFAULT_TTL_SECS: u64 = 7 \* 24 \* 60 \* 60/, '7 dias')
  assert.match(cache, /ttl_continua_expirando_mesmo_com_teto_maior/, 'teste cobre TTL + teto')
})

test('dá para ver o perfil clicando na pessoa (lista de membros)', () => {
  // Antes o member-row não tinha onClick e clicar na fotinha não abria nada.
  // (A primeira ocorrência de member-row no arquivo é a de BOTS, que não tem
  // perfil — por isso procuramos o bloco de membros por cargo/online.)
  assert.match(theme, /onClick=\{\(\) => setProfileFp\(fp\)\}/, 'desktop abre o perfil')
  assert.match(theme, /Ver perfil de/, 'tem title acessível')
  assert.match(theme, /onKeyDown=\{\(e\) => \{ if \(e\.key === 'Enter' \|\| e\.key === ' '\) setProfileFp\(fp\) \}\}/, 'teclado também')
  assert.match(mobile, /setProfilePeer\(\{ fp, name: nick \|\| fp\.slice\(0, 8\) \}\)/, 'celular abre o perfil')
  assert.match(mobile, /setShowMembers\(false\)/, 'fecha a gaveta ao abrir o perfil')
})

test('avatar e nome nas mensagens abrem o perfil', () => {
  const list = readFileSync('src/components/social/MessageList.tsx', 'utf8')
  assert.match(list, /onClick=\{\(\) => onProfile\(authorFp\)\}/, 'clique no avatar/nome chama onProfile')
  assert.match(theme, /onProfile=\{\(fp\) => setProfileFp\(fp\)\}/, 'desktop liga onProfile')
  assert.match(mobile, /onOpenProfile=\{\(fp\) => setProfilePeer/, 'celular liga onOpenProfile')
})
