// Objetos colaborativos de chamada (DI Parte 17.2): protocolo puro, sem transporte.
// Nada aqui cria objetos a partir de mensagens: a integração decide na mão.

export type CollabOpKind = 'add' | 'update' | 'move' | 'delete'
export type CollabObjectType = 'whiteboard' | 'note' | 'diagram' | 'panel'
export type CollabRole = 'owner' | 'editor' | 'viewer'

export interface CollabPayload {
  type?: CollabObjectType
  x?: number
  y?: number
  w?: number
  h?: number
  data?: string
}

export interface CollabOperation {
  kind: CollabOpKind
  objectId: string
  author: string
  lamport: number
  payload?: CollabPayload
}

export interface CollabObject {
  id: string
  type: CollabObjectType
  author: string
  createdLamport: number
  x: number
  y: number
  w: number
  h: number
  data: string
  deleted: boolean
  lamport: number
  lastAuthor: string
  version: number
}

export interface CollabLimits {
  maxObjects: number
  maxDataChars: number
  maxOpsLog: number
  maxLamportJump: number
}

export const DEFAULT_COLLAB_LIMITS: CollabLimits = {
  maxObjects: 200,
  maxDataChars: 2000,
  maxOpsLog: 2000,
  maxLamportJump: 10000,
}

export interface CollabState {
  ownerFp: string
  roles: Record<string, CollabRole>
  base: Record<string, CollabObject>
  objects: Record<string, CollabObject>
  log: CollabOperation[]
  seen: Set<string>
  lamport: number
  limits: CollabLimits
}

export interface CollabApplyResult {
  ok: boolean
  applied: boolean
  reason?: string
}

export interface CollabSnapshot {
  objects: CollabObject[]
  lamport: number
}

const POSITION_BOUND = 100000
const SIZE_MIN = 1
const SIZE_MAX = 10000
const ID_MAX = 64

export function createCollabState(ownerFp: string, limits?: Partial<CollabLimits>): CollabState {
  if (typeof ownerFp !== 'string' || ownerFp.length === 0 || ownerFp.length > ID_MAX) {
    throw new Error('ownerFp inválido')
  }
  return {
    ownerFp,
    roles: { [ownerFp]: 'owner' },
    base: {},
    objects: {},
    log: [],
    seen: new Set(),
    lamport: 0,
    limits: { ...DEFAULT_COLLAB_LIMITS, ...limits },
  }
}

export function collabRoleOf(state: CollabState, fp: string): CollabRole {
  return state.roles[fp] ?? 'viewer'
}

/**
 * Troca o dono sem refazer a história: o log é dobrado na base antes da troca,
 * então decisões passadas do dono antigo (como apagar) continuam valendo.
 */
export function setCollabOwner(
  state: CollabState,
  ownerFp: string,
  participants?: string[],
): boolean {
  if (!validId(ownerFp) || ownerFp === state.ownerFp) return false
  compact(state)
  const anterior = state.ownerFp
  state.ownerFp = ownerFp
  if (anterior && anterior !== ownerFp && state.roles[anterior] === 'owner') {
    state.roles[anterior] = 'editor'
  }
  state.roles[ownerFp] = 'owner'
  for (const fp of Array.isArray(participants) ? participants : []) {
    if (!validId(fp) || fp === ownerFp) continue
    if (!state.roles[fp]) state.roles[fp] = 'editor'
  }
  return true
}

/** IDs curtos e estáveis por autor; o prefixo evita colisão entre peers. */
export function newCollabObjectId(author: string, seq: number, nowMs = Date.now()): string {
  const prefixo = (typeof author === 'string' ? author : '')
    .replace(/[^A-Za-z0-9_-]/g, '')
    .slice(0, 8) || 'peer'
  const n = Number.isInteger(seq) && seq > 0 ? seq : 1
  const t = Number.isFinite(nowMs) ? Math.floor(nowMs) : Date.now()
  return `o-${prefixo}-${t.toString(36)}-${n.toString(36)}`
}

export function setCollabRole(state: CollabState, byFp: string, fp: string, role: CollabRole): boolean {
  if (byFp !== state.ownerFp) return false
  if (role !== 'owner' && role !== 'editor' && role !== 'viewer') return false
  if (typeof fp !== 'string' || fp.length === 0 || fp.length > ID_MAX) return false
  if (fp === state.ownerFp) return role === 'owner'
  state.roles[fp] = role
  return true
}

export function nextLamport(state: CollabState): number {
  return state.lamport + 1
}

export function makeCollabOp(
  kind: CollabOpKind,
  objectId: string,
  author: string,
  lamport: number,
  payload?: CollabPayload,
): CollabOperation {
  const op: CollabOperation = { kind, objectId, author, lamport }
  if (payload) op.payload = payload
  return op
}

const temControle = (v: string): boolean => {
  for (let i = 0; i < v.length; i++) {
    const code = v.charCodeAt(i)
    if (code < 32 || code === 127) return true
  }
  return false
}

const validId = (v: unknown): boolean =>
  typeof v === 'string' && v.length > 0 && v.length <= ID_MAX && !temControle(v)

const finiteNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v)

function payloadProblem(op: CollabOperation, limits: CollabLimits): string | null {
  if (!op.payload) return null
  const p = op.payload
  if (p.data !== undefined) {
    if (typeof p.data !== 'string') return 'data não é texto'
    if (p.data.length > limits.maxDataChars) return 'conteúdo acima do limite'
    if (temControle(p.data)) return 'conteúdo com caractere de controle'
  }
  for (const key of ['x', 'y'] as const) {
    const v = p[key]
    if (v !== undefined && (!finiteNum(v) || Math.abs(v) > POSITION_BOUND)) return `coordenada ${key} fora dos limites`
  }
  for (const key of ['w', 'h'] as const) {
    const v = p[key]
    if (v !== undefined && (!finiteNum(v) || v < SIZE_MIN || v > SIZE_MAX)) return `tamanho ${key} fora dos limites`
  }
  if (p.type !== undefined && !['whiteboard', 'note', 'diagram', 'panel'].includes(p.type)) {
    return 'tipo desconhecido'
  }
  return null
}

function validateOperation(state: CollabState, op: CollabOperation, verifiedAuthor?: string): string | null {
  if (!op || typeof op !== 'object') return 'operação malformada'
  if (!['add', 'update', 'move', 'delete'].includes(op.kind)) return 'operação desconhecida'
  if (!validId(op.objectId) || !validId(op.author)) return 'identificador inválido'
  if (!Number.isInteger(op.lamport) || op.lamport < 1 || op.lamport > Number.MAX_SAFE_INTEGER) {
    return 'relógio inválido'
  }
  if (op.lamport > state.lamport + state.limits.maxLamportJump) return 'relógio muito à frente'
  if (verifiedAuthor !== undefined && verifiedAuthor !== op.author) return 'autor não confere com a identidade autenticada'
  const payloadProblemResult = payloadProblem(op, state.limits)
  if (payloadProblemResult) return payloadProblemResult
  const role = collabRoleOf(state, op.author)
  if (role === 'viewer') return 'sem permissão de escrita'
  return null
}

const opKey = (op: CollabOperation): string => `${op.kind}:${op.author}:${op.lamport}:${op.objectId}`

const cmpOp = (a: CollabOperation, b: CollabOperation): number =>
  a.lamport - b.lamport || (a.author < b.author ? -1 : a.author > b.author ? 1 : 0)

function newer(op: CollabOperation, obj: CollabObject): boolean {
  return op.lamport > obj.lamport || (op.lamport === obj.lamport && op.author > obj.lastAuthor)
}

function applyFields(obj: CollabObject, op: CollabOperation, limits: CollabLimits): void {
  const p = op.payload ?? {}
  if (finiteNum(p.x) && Math.abs(p.x) <= POSITION_BOUND) obj.x = p.x
  if (finiteNum(p.y) && Math.abs(p.y) <= POSITION_BOUND) obj.y = p.y
  if (finiteNum(p.w) && p.w >= SIZE_MIN && p.w <= SIZE_MAX) obj.w = p.w
  if (finiteNum(p.h) && p.h >= SIZE_MIN && p.h <= SIZE_MAX) obj.h = p.h
  if (typeof p.data === 'string' && p.data.length <= limits.maxDataChars) obj.data = p.data
  obj.lamport = op.lamport
  obj.lastAuthor = op.author
  obj.version += 1
}

function applyFoldOp(
  map: Record<string, CollabObject>,
  op: CollabOperation,
  limits: CollabLimits,
  roles: Record<string, CollabRole>,
): void {
  const cur = map[op.objectId]
  if (op.kind === 'add') {
    if (cur) {
      if (!cur.deleted && newer(op, cur)) applyFields(cur, op, limits)
      return
    }
    const p = op.payload ?? {}
    map[op.objectId] = {
      id: op.objectId,
      type: p.type === 'whiteboard' || p.type === 'diagram' || p.type === 'panel' ? p.type : 'note',
      author: op.author,
      createdLamport: op.lamport,
      x: finiteNum(p.x) && Math.abs(p.x) <= POSITION_BOUND ? p.x : 0,
      y: finiteNum(p.y) && Math.abs(p.y) <= POSITION_BOUND ? p.y : 0,
      w: finiteNum(p.w) && p.w >= SIZE_MIN && p.w <= SIZE_MAX ? p.w : 200,
      h: finiteNum(p.h) && p.h >= SIZE_MIN && p.h <= SIZE_MAX ? p.h : 140,
      data: typeof p.data === 'string' && p.data.length <= limits.maxDataChars ? p.data : '',
      deleted: false,
      lamport: op.lamport,
      lastAuthor: op.author,
      version: 1,
    }
    return
  }
  if (!cur || cur.deleted) return
  if (op.kind === 'delete') {
    // Dono da sala apaga qualquer objeto; editor só o próprio — resolvido no
    // fold canônico para não depender da ordem de chegada.
    if (roles[op.author] !== 'owner' && cur.author !== op.author) return
    cur.deleted = true
    cur.lamport = op.lamport
    cur.lastAuthor = op.author
    return
  }
  if (newer(op, cur)) applyFields(cur, op, limits)
}

function enforceLimits(map: Record<string, CollabObject>, limits: CollabLimits): void {
  const entries = Object.values(map)
  const live = entries.filter((o) => !o.deleted)
  if (live.length > limits.maxObjects) {
    live.sort(
      (a, b) => a.createdLamport - b.createdLamport || (a.author < b.author ? -1 : a.author > b.author ? 1 : 0) || (a.id < b.id ? -1 : 1),
    )
    for (const o of live.slice(0, live.length - limits.maxObjects)) delete map[o.id]
  }
  const total = Object.keys(map).length
  if (total > limits.maxObjects * 2) {
    const tombstones = Object.values(map)
      .filter((o) => o.deleted)
      .sort((a, b) => a.lamport - b.lamport || (a.lastAuthor < b.lastAuthor ? -1 : 1))
    for (const o of tombstones.slice(0, total - limits.maxObjects * 2)) delete map[o.id]
  }
}

function foldAll(
  base: Record<string, CollabObject>,
  ops: CollabOperation[],
  limits: CollabLimits,
  roles: Record<string, CollabRole>,
): Record<string, CollabObject> {
  const map: Record<string, CollabObject> = {}
  for (const id of Object.keys(base)) map[id] = { ...base[id] }
  for (const op of [...ops].filter((o) => o && validId(o.objectId) && validId(o.author)).sort(cmpOp)) {
    applyFoldOp(map, op, limits, roles)
  }
  enforceLimits(map, limits)
  return map
}

function compact(state: CollabState): void {
  state.base = foldAll(state.base, state.log, state.limits, state.roles)
  state.log = []
  state.seen.clear()
}

export function applyCollabOperation(
  state: CollabState,
  op: CollabOperation,
  verifiedAuthor?: string,
): CollabApplyResult {
  const problem = validateOperation(state, op, verifiedAuthor)
  if (problem) return { ok: false, applied: false, reason: problem }
  const key = opKey(op)
  if (state.seen.has(key)) return { ok: false, applied: false, reason: 'duplicada' }
  state.log.push(op)
  state.seen.add(key)
  state.lamport = Math.max(state.lamport, op.lamport)
  if (state.log.length > state.limits.maxOpsLog) compact(state)
  state.objects = foldAll(state.base, state.log, state.limits, state.roles)
  return { ok: true, applied: true }
}

export function mergeCollabOps(state: CollabState, ops: CollabOperation[]): CollabApplyResult[] {
  const results: CollabApplyResult[] = []
  for (const op of [...(Array.isArray(ops) ? ops : [])].sort(cmpOp)) {
    results.push(applyCollabOperation(state, op))
  }
  return results
}

export function liveCollabObjects(state: CollabState): CollabObject[] {
  return Object.values(state.objects)
    .filter((o) => !o.deleted)
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
}

export function snapshotCollab(state: CollabState): CollabSnapshot {
  return { objects: liveCollabObjects(state), lamport: state.lamport }
}

export function restoreCollabSnapshot(
  snap: CollabSnapshot,
  ownerFp: string,
  limits?: Partial<CollabLimits>,
): CollabState {
  const state = createCollabState(ownerFp, limits)
  const base: Record<string, CollabObject> = {}
  for (const o of Array.isArray(snap?.objects) ? snap.objects : []) {
    if (o && validId(o.id) && !o.deleted) base[o.id] = { ...o }
  }
  state.base = base
  state.objects = { ...base }
  state.lamport = finiteNum(snap?.lamport) && snap.lamport > 0 ? Math.floor(snap.lamport) : 0
  return state
}

export function opsSince(state: CollabState, sinceLamport: number): CollabOperation[] {
  const from = finiteNum(sinceLamport) && sinceLamport > 0 ? Math.floor(sinceLamport) : 0
  return state.log.filter((op) => op.lamport > from).sort(cmpOp)
}
