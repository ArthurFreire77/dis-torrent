// Gate fail-closed do workflow de release: nenhum asset é publicado sem
// manifesto assinado 2-de-3 e sem `verify-release.mjs` retornar PASS.
//
// Uso: node scripts/ci-verify-manifest.mjs --dist <pasta> [--manifest <bin>] [--trust <txt>]
//
// Sem manifesto, com assinatura insuficiente, com asset fora do nome esperado
// ou com asset extra na pasta: sai com código != 0 e NADA é publicado.
import { execFileSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'

function fail(msg) {
  console.error(`::error::${msg}`)
  process.exit(1)
}

function parseArgv(argv, { multi = [], flags = [] } = {}) {
  const out = new Map()
  for (let i = 0; i < argv.length; i += 1) {
    if (!argv[i].startsWith('--')) continue
    const key = argv[i].slice(2)
    if (flags.includes(key)) {
      out.set(key, true)
      continue
    }
    const value = argv[i + 1]
    if (value === undefined || value.startsWith('--')) fail(`--${key} precisa de valor`)
    if (multi.includes(key)) out.set(key, [...(out.get(key) ?? []), value])
    else out.set(key, value)
    i += 1
  }
  return out
}

const args = parseArgv(process.argv.slice(2), { multi: ['file'] })
const dist = args.get('dist') ?? 'artifacts'
if (!existsSync(dist)) fail(`pasta de assets não encontrada: ${dist}`)

// Versão e tag: o núcleo N.N.N do package.json é a fonte; a tag é limpa.
const pkgVersion = JSON.parse(readFileSync('package.json', 'utf8')).version
const core = pkgVersion.split('-')[0]
if (!/^\d+\.\d+\.\d+$/.test(core)) fail(`versão do package.json sem núcleo N.N.N: ${pkgVersion}`)
const tag = args.get('tag') ?? `v${core}`
if (tag.replace(/^v/, '') !== core) fail(`tag ${tag} não corresponde ao núcleo ${core}`)

// Os quatro assets obrigatórios, com o MESMO padrão do release-assets.mjs local.
const esperados = [
  `DisTorrent_${pkgVersion}_x64_setup.exe`,
  `DisTorrent_${pkgVersion}_arm64.apk`,
  `DisTorrent_${pkgVersion}_amd64.deb`,
  `DisTorrent_${pkgVersion}_amd64.AppImage`,
]

// 1) Manifesto presente, ou nada é publicado.
const manifest = args.get('manifest') ?? join(dist, 'distorrent-manifest.bin')
if (!existsSync(manifest)) {
  fail(
    'distorrent-manifest.bin ausente — release recusada (fail-closed). ' +
      'Gere e assine com `node scripts/release-assets.mjs <versao>` na máquina do mantenedor ' +
      'e informe a URL do manifesto no input `manifest_url` desta execução.',
  )
}

// 2) Conjunto de confiança: arquivo externo ou derivado do bootstrap PÚBLICO
//    embutido no repositório (chaves públicas, sem segredo algum).
function bootstrapTrust() {
  const src = readFileSync('distorrent-core/src/release/trust_keys.rs', 'utf8')
  const m = src.match(/TRUST_SET_BOOTSTRAP: &str = "([^"]*)"/)
  if (!m || !m[1].trim()) {
    fail('TRUST_SET_BOOTSTRAP vazio ou ausente — não há com que verificar')
  }
  const dir = mkdtempSync(join(tmpdir(), 'distorrent-trust-'))
  const path = join(dir, 'trust-set.txt')
  writeFileSync(path, `${m[1].trim()}\n`, 'utf8')
  return path
}
const trust = args.get('trust') ?? bootstrapTrust()

// 3) Assets extras não podem ser publicados junto: só nomes no padrão da
//    versão. O APK assinado é gerado localmente e anexado à parte (o CI não
//    tem keystore), então exigimos >= 1 asset no padrão, não os quatro.
const instalaveis = readdirSync(dist, { recursive: false }).filter((f) =>
  /\.(exe|apk|deb|AppImage|msi|rpm|dmg)$/i.test(f),
)
const extra = instalaveis.filter((f) => !esperados.includes(f))
if (extra.length) {
  fail(`assets fora do padrão da versão ${pkgVersion}: ${extra.join(', ')}`)
}
const presentes = esperados.filter((n) => instalaveis.includes(n))
if (presentes.length === 0) {
  fail(`nenhum asset no padrão da versão ${pkgVersion} — nada verificável para publicar`)
}
const ausentes = esperados.filter((n) => !presentes.includes(n))
if (ausentes.length) {
  console.log(`::warning::assets ausentes (gerados/anexados fora do CI): ${ausentes.join(', ')}`)
}

// 4) Verificação independente: decode próprio, reencode byte-a-byte,
//    assinaturas 2-de-3 e hash/tamanho de CADA asset local presente.
const verifyArgs = [
  'tools/release-trust/verify-release.mjs',
  '--manifest',
  manifest,
  '--trust',
  trust,
  ...presentes.map((n) => ['--file', `${n}=${join(dist, n)}`]).flat(),
]
let saida
try {
  saida = execFileSync('node', verifyArgs, { encoding: 'utf8' })
} catch (e) {
  console.error(String(e.stdout ?? ''))
  console.error(String(e.stderr ?? ''))
  fail('verify-release.mjs falhou — manifesto ou asset inválido, NÃO publicar')
}
console.log(saida)
if (!/^PASS\b/m.test(saida)) {
  fail('verificador não retornou PASS — NÃO publicar')
}

console.log(
  `gate OK: manifesto PASS, tag ${tag}, ${presentes.length} asset(s) conferido(s) contra o hash assinado.`,
)
