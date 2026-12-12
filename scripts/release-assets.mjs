// Fecha uma release: manifesto com hashes reais, assinatura 2-de-3,
// verificação independente e upload de todos os assets.
//
// Uso: node scripts/release-assets.mjs <versao> [--notes <arquivo>]
//
// Aborta se: faltar asset, faltarem as notas ou o verificador não der PASS.
import { execFileSync } from 'node:child_process'
import { existsSync, statSync } from 'node:fs'
import { basename, join } from 'node:path'
import { homedir } from 'node:os'

const version = process.argv[2]
if (!version) {
  console.error('uso: node scripts/release-assets.mjs <versao>')
  process.exit(2)
}
const core = version.split('-')[0]
const tag = `v${core}`
const dir = 'dist-release'
const root = process.cwd()

const required = [
  `DisTorrent_${version}_x64_setup.exe`,
  `DisTorrent_${version}_arm64.apk`,
  `DisTorrent_${version}_amd64.deb`,
  `DisTorrent_${version}_amd64.AppImage`,
]
const assets = required.map((n) => join(dir, n))
const faltando = assets.filter((p) => !existsSync(p))
if (faltando.length) {
  console.error('assets ausentes:')
  for (const p of faltando) console.error(`  ${p}`)
  process.exit(1)
}
for (const p of assets) {
  console.log(`${basename(p)}  ${(statSync(p).size / 1048576).toFixed(1)} MB`)
}

const notesArg = process.argv.indexOf('--notes')
const notes =
  notesArg > 0 ? process.argv[notesArg + 1] : join(dir, `notes-${core}.md`)
if (!existsSync(notes)) {
  console.error(`notas ausentes: ${notes}`)
  process.exit(1)
}

function run(cmd, args, opts = {}) {
  console.log(`\n$ ${cmd} ${args.join(' ')}`)
  return execFileSync(cmd, args, { stdio: 'inherit', cwd: root, ...opts })
}

// 1) Manifesto com tamanho e sha256 reais.
const env = { ...process.env, GIT_COMMIT: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim() }
run('node', ['scripts/make-manifest.mjs', version, tag, ...assets], { env })

// 2) Assinatura 2-de-3 (chaves ficam fora do repo).
const keys = join(homedir(), '.distorrent-release-keys')
const keyFiles = ['signer-1.key', 'signer-2.key'].map((k) => join(keys, k))
for (const k of keyFiles) {
  if (!existsSync(k)) {
    console.error(`chave ausente: ${k}`)
    process.exit(1)
  }
}
const trust = join(keys, 'trust-set.txt')
run('node', [
  'tools/release-trust/sign-release.mjs',
  '--manifest',
  join(dir, `release-${core}.json`),
  '--trust',
  trust,
  '--key',
  keyFiles[0],
  '--key',
  keyFiles[1],
  '--asset-dir',
  dir,
  '--refresh-hashes',
  '--out',
  join(dir, 'distorrent-manifest'),
])

// 3) Verificação independente: PASS ou não publica.
const verify = execFileSync(
  'node',
  [
    'tools/release-trust/verify-release.mjs',
    '--manifest',
    join(dir, 'distorrent-manifest.bin'),
    '--trust',
    trust,
    ...assets.flatMap((p) => ['--file', `${basename(p)}=${p}`]),
  ],
  { cwd: root, encoding: 'utf8' },
)
console.log(verify)
if (!/^PASS\b/m.test(verify)) {
  console.error('verificador não retornou PASS — NÃO publicar')
  process.exit(1)
}

// 4) Upload (o publish-release resolve a release pela tag e sobe os assets).
run(
  'node',
  [
    'scripts/publish-release.mjs',
    tag,
    notes,
    ...assets,
    join(dir, 'distorrent-manifest.bin'),
  ],
  { env: { ...process.env, RELEASE_VERSION: version } },
)

console.log(`\nrelease ${tag} publicada.`)
console.log(`https://github.com/ArthurFreire77/dis-torrent/releases/tag/${tag}`)
