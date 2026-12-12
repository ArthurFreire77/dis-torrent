import test from 'node:test'
import assert from 'node:assert/strict'
import {
  isMemoryPermissionError,
  memoryMatchesQuery,
  sanitizeMemoryBody,
  sanitizeMemoryLine,
  sanitizeMemoryText,
  validateMemoryDraft,
  type MemoryItemView,
  MEMORY_LIMITS,
} from '../src/services/communityMemory.ts'

function item(overrides: Partial<MemoryItemView>): MemoryItemView {
  return {
    id: 'mem_1',
    community_id: 'c1',
    title: 'Regras do servidor',
    body: 'sem spam',
    category: 'regras',
    links: [],
    author_fp: 'owner',
    created_at: 1,
    updated_at: 1,
    version: 1,
    public: true,
    history: [],
    ...overrides,
  }
}

test('sanitização remove sequências executáveis em qualquer caixa', () => {
  const out = sanitizeMemoryText('<SCRIPT>alert(1)</SCRIPT> ok <Iframe src=x> javascript:bad')
  const low = out.toLowerCase()
  assert.ok(!low.includes('<script'))
  assert.ok(!low.includes('</script'))
  assert.ok(!low.includes('<iframe'))
  assert.ok(!low.includes('javascript:'))
  assert.ok(out.includes('ok'))
})

test('linha remove controle, < e >; corpo preserva quebra de linha e tab', () => {
  assert.equal(sanitizeMemoryLine('  <b>Olá</b>\u{0}\u{7} '), 'bOlá/b')
  assert.equal(sanitizeMemoryBody('linha1\nlinha2\tfim\u{0}'), 'linha1\nlinha2\tfim')
})

test('validação: título obrigatório e limites espelham o core', () => {
  assert.ok(validateMemoryDraft({ title: '  ', body: '', category: '', links: [], isPublic: true }).length > 0)

  const longo = 'a'.repeat(MEMORY_LIMITS.maxTitle + 1)
  const errosTitulo = validateMemoryDraft({ title: longo, body: '', category: '', links: [], isPublic: true })
  assert.ok(errosTitulo.some((e) => e.includes('título')))

  const corpo = 'b'.repeat(MEMORY_LIMITS.maxBody + 1)
  const errosCorpo = validateMemoryDraft({ title: 'ok', body: corpo, category: '', links: [], isPublic: true })
  assert.ok(errosCorpo.some((e) => e.includes('corpo')))

  const links17 = Array.from({ length: MEMORY_LIMITS.maxLinks + 1 }, (_, i) => `mem_${i}`)
  const errosLinks = validateMemoryDraft({ title: 'ok', body: '', category: '', links: links17, isPublic: true })
  assert.ok(errosLinks.some((e) => e.includes('links')))

  const errosSelf = validateMemoryDraft(
    { title: 'ok', body: '', category: '', links: ['mem_1'], isPublic: true },
    'mem_1',
  )
  assert.ok(errosSelf.some((e) => e.includes('si mesmo')))
})

test('validação aceita rascunho dentro dos limites', () => {
  const erros = validateMemoryDraft({
    title: 'Decisão da semana',
    body: 'Texto com \n quebra',
    category: 'decisões',
    links: ['mem_2', 'mem_3'],
    isPublic: false,
  })
  assert.deepEqual(erros, [])
})

test('busca local cobre título, corpo e categoria; filtro de categoria é exato', () => {
  const it = item({})
  assert.equal(memoryMatchesQuery(it, 'spam', ''), true)
  assert.equal(memoryMatchesQuery(it, 'REGRAS', ''), true, 'título e categoria batem')
  assert.equal(memoryMatchesQuery(it, 'inexistente', ''), false)
  assert.equal(memoryMatchesQuery(it, '', 'regras'), true)
  assert.equal(memoryMatchesQuery(it, '', 'tutoriais'), false)
  assert.equal(memoryMatchesQuery(it, 'SEM', 'regras'), true)
})

test('item privado também é pesquisável pelo próprio dono/autor', () => {
  const priv = item({ public: false, author_fp: 'eu' })
  assert.equal(memoryMatchesQuery(priv, 'spam', ''), true)
})

test('erro de permissão do backend é reconhecido para a UI refletir', () => {
  assert.equal(isMemoryPermissionError('sem permissão para ler a memória da comunidade'), true)
  assert.equal(isMemoryPermissionError('comunidade não encontrada'), false)
})
