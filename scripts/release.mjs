// Publica uma versão nova de ponta a ponta: bump, build, manifesto, assinatura
// 2-de-3, verificação e upload.
//
// Uso:
//   node scripts/release.mjs 1.1.78-pre-alpha "dist-release/notes-1.1.78.md"
//   node scripts/release.mjs 1.1.78-pre-alpha --notes-from 1.1.77
//
// Por que existe: o processo manual tinha muitos passos e cada esquecimento
// custava uma release quebrada (manifesto ausente = cliente recusa atualizar;
// binário antigo empacotado = "instala e não muda de versão"). Aqui a ordem é
// fixa e qualquer etapa que falhe aborta antes de publicar.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { basename } from 'node:path'

const [version, notesArg] = process.argv.slice(2)
if (!version || !/^\d+\.\d+\.\d+(?:-[a-z0-9.-]+)?$/i.test(version)) {
  console.error('uso: node scripts/release.mjs <versao> <notes.md | --notes-from X.Y.Z>')
  process.exit(2)
}
const core = version.split('-')[0]
const tag = `v${core}`
const root = process.cwd()

function run(cmd, args, opts = {}) {
  console.log(`\n$ ${cmd} ${args.join(' ')}`)
  return execFileSync(cmd, args, { stdio: 'inherit', cwd: root, ...opts })
}

// 1) Notas da release.
let notesFile = notesArg
if (!notesArg || notesArg.startsWith('--notes-from')) {
  const from = notesArg?.split('=')[1] ?? notesArg?.split(' ')[1]
  if (!from) {
    console.error('informe o arquivo de notas ou --notes-from <versao anterior>')
    process.exit(2)
  }
  notesFile = `dist-release/notes-${core}.md`
  if (!existsSync(notesFile)) {
    console.error(`notas ausentes: crie ${notesFile} (não invento changelog)`)
    process.exit(2)
  }
}
if (!existsSync(notesFile)) {
  console.error(`notas ausentes: ${notesFile}`)
  process.exit(2)
}

// 2) Bump da versão nos arquivos que o build lê.
// `package-lock.json` tem `version` em cada dependência: trocar todas
// corromperia o lockfile. Só as duas do projeto (raiz e `packages[""]`).
const bump = [
  ['package.json', /"version":\s*"[^"]+"/, `"version": "${version}"`],
]
for (const [file, re, replacement] of bump) {
  const raw = readFileSync(file, 'utf8')
  const out = raw.replace(re, replacement)
  if (out !== raw) writeFileSync(file, out)
}
{
  const file = 'package-lock.json'
  const raw = readFileSync(file, 'utf8')
  const lines = raw.split('\n')
  // Linha 3 = versão do arquivo; dentro de `packages[""]` a 2ª ocorrência.
  let vistas = 0
  const out = lines
    .map((l) => {
      if (!/"version":\s*"/.test(l)) return l
      vistas += 1
      return vistas <= 2 ? l.replace(/"version":\s*"[^"]+"/, `"version": "${version}"`) : l
    })
    .join('\n')
  if (out !== raw) writeFileSync(file, out)
}
for (const file of ['src-tauri/tauri.conf.json']) {
  const raw = readFileSync(file, 'utf8')
  const out = raw.replace(/"version":\s*"[^"]+"/, `"version": "${version}"`)
  if (out !== raw) writeFileSync(file, out)
}
for (const file of ['src-tauri/Cargo.toml']) {
  const raw = readFileSync(file, 'utf8')
  const out = raw.replace(/^version = "[^"]+"/m, `version = "${version}"`)
  if (out !== raw) writeFileSync(file, out)
}
{
  const file = 'src-tauri/Cargo.lock'
  const raw = readFileSync(file, 'utf8')
  const out = raw.replace(
    /(name = "distorent-cli"\nversion = )"[^"]+"/,
    `$1"${version}"`,
  )
  if (out !== raw) writeFileSync(file, out)
}
console.log(`\nversão -> ${version}`)

// 3) Commit do bump (o build tem de apontar para um commit publicado).
run('git', ['add', '-A'])
run('git', ['commit', '-m', `chore(release): ${version}`])
run('git', ['push', 'origin', 'HEAD'])

// 4) Build Windows + instalador (o único que esta máquina faz sozinha).
run('powershell', [
  '-NoProfile',
  '-ExecutionPolicy',
  'Bypass',
  '-File',
  'scripts/build-installer.ps1',
  '-Scan',
])

const setup = `src-tauri/target/release/bundle/inno/DisTorrent_${version}_x64_setup.exe`
if (!existsSync(setup)) {
  console.error(`instalador não gerado: ${setup}`)
  process.exit(1)
}
// Copia para dist-release, onde o manifesto procura os assets.
const dest = `dist-release/${basename(setup)}`
writeFileSync(dest, readFileSync(setup))
console.log(`\nasset: ${dest}`)

console.log(`
Build Windows pronto. Para uma release completa, os outros assets precisam
existir em dist-release com o nome desta versão:

  DisTorrent_${version}_amd64.deb
  DisTorrent_${version}_amd64.AppImage
  DisTorrent_${version}_arm64.apk

Gere-os com:
  wsl -d Ubuntu -- bash -lc "cd /mnt/e/Programas/dis-torrent && bash scripts/wsl-build-linux.sh"
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-android.ps1

Depois rode:
  node scripts/release-assets.mjs ${version}
`)
