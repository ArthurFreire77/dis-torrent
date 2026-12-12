// Community Memory (DI Parte 13): criação explícita, permissões e histórico.
// O backend é a autoridade; aqui só espelhamos limites e filtragem local.
import { invoke } from '@tauri-apps/api/core'

export const MEMORY_LIMITS = {
  maxItems: 200,
  maxTitle: 120,
  maxBody: 8000,
  maxCategory: 40,
  maxLinks: 16,
} as const

export interface MemoryRevisionView {
  version: number
  title: string
  body: string
  category: string
  links: string[]
  edited_by: string
  edited_at: number
}

export interface MemoryItemView {
  id: string
  community_id: string
  title: string
  body: string
  category: string
  links: string[]
  author_fp: string
  created_at: number
  updated_at: number
  version: number
  public: boolean
  history: MemoryRevisionView[]
}

export interface MemoryPageView {
  items: MemoryItemView[]
  next_cursor_ts: number | null
  next_cursor_id: string
  total: number
}

export interface MemoryDraft {
  title: string
  body: string
  category: string
  links: string[]
  isPublic: boolean
}

export interface MemoryListOpts {
  q?: string
  category?: string
  cursorTs?: number | null
  cursorId?: string | null
  limit?: number | null
}

export function communityMemoryList(communityId: string, opts?: MemoryListOpts) {
  return invoke<MemoryPageView>('community_memory_list', {
    communityId,
    q: opts?.q ?? null,
    category: opts?.category ?? null,
    cursorTs: opts?.cursorTs ?? null,
    cursorId: opts?.cursorId ?? null,
    limit: opts?.limit ?? null,
  })
}

export function communityMemoryGet(communityId: string, itemId: string) {
  return invoke<MemoryItemView>('community_memory_get', { communityId, itemId })
}

export function communityMemorySave(communityId: string, draft: MemoryDraft, itemId?: string | null) {
  return invoke<MemoryItemView>('community_memory_save', {
    communityId,
    itemId: itemId ?? null,
    title: draft.title,
    body: draft.body,
    category: draft.category,
    links: draft.links,
    isPublic: draft.isPublic,
  })
}

export function communityMemoryDelete(communityId: string, itemId: string) {
  return invoke<void>('community_memory_delete', { communityId, itemId })
}

export function communityMemoryHistory(communityId: string, itemId: string) {
  return invoke<MemoryRevisionView[]>('community_memory_history', { communityId, itemId })
}

export function communityMemoryCategories(communityId: string) {
  return invoke<[string, number][]>('community_memory_categories', { communityId })
}

const MEMORY_FORBIDDEN = ['<script', '</script', '<iframe', 'javascript:']

/** Espelha o sanitizador do core: remove sequências executáveis (caixa-insensível). */
export function sanitizeMemoryText(raw: string): string {
  let s = raw
  for (;;) {
    const low = s.toLowerCase()
    let hit = -1
    let hitLen = 0
    for (const pat of MEMORY_FORBIDDEN) {
      const pos = low.indexOf(pat)
      if (pos !== -1 && (hit === -1 || pos < hit)) {
        hit = pos
        hitLen = pat.length
      }
    }
    if (hit === -1) return s
    s = s.slice(0, hit) + s.slice(hit + hitLen)
  }
}

/** Linha única (título/categoria): sem controle, sem <>, sem quebra. */
export function sanitizeMemoryLine(raw: string): string {
  return sanitizeMemoryText(raw)
    .split('')
    .filter((c) => {
      const code = c.charCodeAt(0)
      return code >= 32 && c !== '<' && c !== '>'
    })
    .join('')
    .trim()
}

/** Corpo: mantém \n e \t; remove os demais caracteres de controle. */
export function sanitizeMemoryBody(raw: string): string {
  return sanitizeMemoryText(raw)
    .split('')
    .filter((c) => {
      const code = c.charCodeAt(0)
      return (code >= 32 && code !== 127) || c === '\n' || c === '\t'
    })
    .join('')
    .trim()
}

/** Validação espelhada do core. Devolve erros em pt-BR; vazio = ok. */
export function validateMemoryDraft(draft: MemoryDraft, editingId?: string | null): string[] {
  const errors: string[] = []
  const title = sanitizeMemoryLine(draft.title)
  const category = sanitizeMemoryLine(draft.category)
  const body = sanitizeMemoryBody(draft.body)
  if (!title) errors.push('título obrigatório')
  if (title.length > MEMORY_LIMITS.maxTitle) errors.push(`título passa de ${MEMORY_LIMITS.maxTitle} caracteres`)
  if (body.length > MEMORY_LIMITS.maxBody) errors.push(`corpo passa de ${MEMORY_LIMITS.maxBody} caracteres`)
  if (category.length > MEMORY_LIMITS.maxCategory)
    errors.push(`categoria passa de ${MEMORY_LIMITS.maxCategory} caracteres`)
  const links = draft.links.filter((l, i) => l && draft.links.indexOf(l) === i)
  if (links.length !== draft.links.length) errors.push('links repetidos')
  if (links.length > MEMORY_LIMITS.maxLinks)
    errors.push(`máximo de ${MEMORY_LIMITS.maxLinks} links por item`)
  if (editingId && links.includes(editingId)) errors.push('item não pode apontar para si mesmo')
  return errors
}

/** Busca/filtro local (mesma regra do core: título, corpo ou categoria). */
export function memoryMatchesQuery(item: MemoryItemView, q: string, category: string): boolean {
  const qn = sanitizeMemoryLine(q).toLowerCase()
  const cat = sanitizeMemoryLine(category).toLowerCase()
  if (cat && item.category.toLowerCase() !== cat) return false
  if (!qn) return true
  return (
    item.title.toLowerCase().includes(qn) ||
    item.body.toLowerCase().includes(qn) ||
    item.category.toLowerCase().includes(qn)
  )
}

/** Erro de permissão vindo do backend (UI só reflete, nunca decide sozinha). */
export function isMemoryPermissionError(message: string): boolean {
  return /sem permissão/i.test(message)
}
