// Objetos colaborativos de chamada (DI Parte 17.2): sessão + fio, sem DOM.
// Cada peer só aceita operação cujo autor é o próprio remetente autenticado;
// por isso a recuperação pede a cada autor o que ele mesmo escreveu.

import {
  applyCollabOperation,
  collabRoleOf,
  createCollabState,
  liveCollabObjects,
  makeCollabOp,
  newCollabObjectId,
  nextLamport,
  setCollabOwner,
  setCollabRole,
  type CollabApplyResult,
  type CollabLimits,
  type CollabObject,
  type CollabObjectType,
  type CollabOperation,
  type CollabPayload,
  type CollabRole,
  type CollabState,
} from './collabObjects.ts'

export const COLLAB_MID = 'distorrent-collab'
export const COLLAB_WIRE_VERSION = 1
export const COLLAB_MAX_WIRE_CHARS = 300_000
export const COLLAB_MAX_OPS_PER_MESSAGE = 100

export type CollabWire =
  | { t: 'collab'; v: 1; k: 'op'; op: CollabOperation }
  | { t: 'collab'; v: 1; k: 'ops'; ops: CollabOperation[] }
  | { t: 'collab'; v: 1; k: 'request'; have: number }
  | { t: 'collab'; v: 1; k: 'role'; fp: string; role: CollabRole }

export interface CollabView {
  callId: string
  myFp: string
  ownerFp: string
  myRole: CollabRole
  canWrite: boolean
  participants: string[]
  roles: Record<string, CollabRole>
  objects: CollabObject[]
  lamport: number
  limits: CollabLimits
}

export interface CollabLocalResult extends CollabApplyResult {
  op?: CollabOperation
}

const ID_MAX = 64
const viewRetida = (v: unknown): v is string =>
  typeof v === 'string' && v.length > 0 && v.length <= ID_MAX

export function isCollabOperation(value: unknown): value is CollabOperation {
  if (!value || typeof value !== 'object') return false
  const op = value as Partial<CollabOperation>
  return (
    (op.kind === 'add' || op.kind === 'update' || op.kind === 'move' || op.kind === 'delete')
    && viewRetida(op.objectId)
    && viewRetida(op.author)
    && Number.isInteger(op.lamport)
    && (op.lamport as number) > 0
  )
}

function encode(wire: CollabWire): string {
  return JSON.stringify(wire)
}

export function encodeCollabOp(op: CollabOperation): string {
  return encode({ t: 'collab', v: COLLAB_WIRE_VERSION, k: 'op', op })
}

export function encodeCollabOps(ops: CollabOperation[]): string {
  return encode({ t: 'collab', v: COLLAB_WIRE_VERSION, k: 'ops', ops })
}

export function encodeCollabRequest(have: number): string {
  return encode({ t: 'collab', v: COLLAB_WIRE_VERSION, k: 'request', have })
}

export function encodeCollabRole(fp: string, role: CollabRole): string {
  return encode({ t: 'collab', v: COLLAB_WIRE_VERSION, k: 'role', fp, role })
}

/**
 * Decodifica o fio com limites duros. O payload de uma operação em si é
 * validado pelo protocolo puro antes de entrar no estado.
 */
export function decodeCollabWire(raw: unknown): CollabWire | null {
  if (typeof raw !== 'string' || raw.length === 0 || raw.length > COLLAB_MAX_WIRE_CHARS) return null
  let parsed: any = null
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  if (!parsed || typeof parsed !== 'object' || parsed.t !== 'collab' || parsed.v !== COLLAB_WIRE_VERSION) {
    return null
  }
  if (parsed.k === 'op') {
    return isCollabOperation(parsed.op)
      ? { t: 'collab', v: COLLAB_WIRE_VERSION, k: 'op', op: parsed.op }
      : null
  }
  if (parsed.k === 'ops') {
    if (!Array.isArray(parsed.ops) || parsed.ops.length === 0 || parsed.ops.length > COLLAB_MAX_OPS_PER_MESSAGE) {
      return null
    }
    if (!parsed.ops.every(isCollabOperation)) return null
    return { t: 'collab', v: COLLAB_WIRE_VERSION, k: 'ops', ops: parsed.ops }
  }
  if (parsed.k === 'request') {
    if (!Number.isInteger(parsed.have) || parsed.have < 0) return null
    return { t: 'collab', v: COLLAB_WIRE_VERSION, k: 'request', have: parsed.have }
  }
  if (parsed.k === 'role') {
    if (!viewRetida(parsed.fp)) return null
    if (parsed.role !== 'owner' && parsed.role !== 'editor' && parsed.role !== 'viewer') return null
    return { t: 'collab', v: COLLAB_WIRE_VERSION, k: 'role', fp: parsed.fp, role: parsed.role }
  }
  return null
}

function normalizarParticipantes(participants: string[], myFp: string): string[] {
  const out: string[] = []
  for (const fp of [myFp, ...(Array.isArray(participants) ? participants : [])]) {
    if (!viewRetida(fp) || out.includes(fp)) continue
    out.push(fp)
  }
  return out.sort()
}

/** Dono determinístico: menor fingerprint da chamada. Se ele sai, o próximo assume. */
function donoDe(participants: string[], fallback: string): string {
  for (const fp of participants) if (viewRetida(fp)) return fp
  return fallback
}

export interface CallCollabSessionOptions {
  callId: string
  myFp: string
  participants: string[]
  limits?: Partial<CollabLimits>
  now?: () => number
}

export class CallCollabSession {
  readonly callId: string
  readonly myFp: string
  private state: CollabState
  private participants: string[]
  private authored: CollabOperation[] = []
  private seq = 0
  private readonly now: () => number

  constructor(opts: CallCollabSessionOptions) {
    if (!viewRetida(opts.callId) || !viewRetida(opts.myFp)) {
      throw new Error('sessão colaborativa sem chamada ou identidade')
    }
    this.callId = opts.callId
    this.myFp = opts.myFp
    this.now = opts.now ?? (() => Date.now())
    this.participants = normalizarParticipantes(opts.participants, opts.myFp)
    const dono = donoDe(this.participants, opts.myFp)
    this.state = createCollabState(dono, opts.limits)
    for (const fp of this.participants) {
      if (fp !== dono) setCollabRole(this.state, dono, fp, 'editor')
    }
  }

  get ownerFp(): string {
    return this.state.ownerFp
  }

  get lamport(): number {
    return this.state.lamport
  }

  view(): CollabView {
    const roles: Record<string, CollabRole> = {}
    for (const fp of this.participants) roles[fp] = collabRoleOf(this.state, fp)
    const myRole = collabRoleOf(this.state, this.myFp)
    return {
      callId: this.callId,
      myFp: this.myFp,
      ownerFp: this.state.ownerFp,
      myRole,
      canWrite: myRole !== 'viewer',
      participants: [...this.participants],
      roles,
      objects: liveCollabObjects(this.state),
      lamport: this.state.lamport,
      limits: { ...this.state.limits },
    }
  }

  canWrite(): boolean {
    return collabRoleOf(this.state, this.myFp) !== 'viewer'
  }

  /**
   * Atualiza o roster. O dono é recalculado de forma determinística; a troca
   * compacta o log para que decisões do dono anterior não mudem de sentido.
   */
  rosterChanged(participants: string[]): boolean {
    const next = normalizarParticipantes(participants, this.myFp)
    const antes = this.participants.join('\n')
    this.participants = next
    let changed = antes !== next.join('\n')
    const dono = donoDe(next, this.myFp)
    if (dono !== this.state.ownerFp) {
      if (setCollabOwner(this.state, dono, next)) changed = true
    }
    for (const fp of next) {
      if (fp === this.state.ownerFp) continue
      if (!this.state.roles[fp] && setCollabRole(this.state, this.state.ownerFp, fp, 'editor')) {
        changed = true
      }
    }
    return changed
  }

  private local(
    kind: 'add' | 'update' | 'move' | 'delete',
    objectId: string,
    payload?: CollabPayload,
  ): CollabLocalResult {
    if (!this.canWrite()) return { ok: false, applied: false, reason: 'sem permissão de escrita' }
    if (this.authored.length >= this.state.limits.maxOpsLog) {
      return { ok: false, applied: false, reason: 'limite de operações da chamada atingido' }
    }
    const op = makeCollabOp(kind, objectId, this.myFp, nextLamport(this.state), payload)
    const result = applyCollabOperation(this.state, op, this.myFp)
    if (!result.ok) return result
    this.authored.push(op)
    return { ...result, op }
  }

  localAdd(type: CollabObjectType, payload: CollabPayload = {}, objectId?: string): CollabLocalResult {
    const id = objectId && viewRetida(objectId) ? objectId : newCollabObjectId(this.myFp, ++this.seq, this.now())
    return this.local('add', id, { ...payload, type })
  }

  localUpdate(objectId: string, payload: CollabPayload): CollabLocalResult {
    if (!viewRetida(objectId)) return { ok: false, applied: false, reason: 'objeto inválido' }
    return this.local('update', objectId, payload)
  }

  localMove(objectId: string, x: number, y: number): CollabLocalResult {
    if (!viewRetida(objectId)) return { ok: false, applied: false, reason: 'objeto inválido' }
    return this.local('move', objectId, { x, y })
  }

  localDelete(objectId: string): CollabLocalResult {
    if (!viewRetida(objectId)) return { ok: false, applied: false, reason: 'objeto inválido' }
    return this.local('delete', objectId)
  }

  localSetRole(fp: string, role: CollabRole): boolean {
    if (this.myFp !== this.state.ownerFp) return false
    if (!this.participants.includes(fp) || fp === this.state.ownerFp) return false
    return setCollabRole(this.state, this.myFp, fp, role)
  }

  remoteOp(op: CollabOperation, fromFp: string): CollabApplyResult {
    if (!viewRetida(fromFp) || fromFp === this.myFp) {
      return { ok: false, applied: false, reason: 'remetente inválido' }
    }
    if (!this.participants.includes(fromFp)) {
      return { ok: false, applied: false, reason: 'remetente fora da chamada' }
    }
    if (!isCollabOperation(op)) return { ok: false, applied: false, reason: 'operação malformada' }
    if (op.author !== fromFp) {
      return { ok: false, applied: false, reason: 'autor não confere com a identidade autenticada' }
    }
    return applyCollabOperation(this.state, op, fromFp)
  }

  remoteOps(ops: CollabOperation[], fromFp: string): CollabApplyResult[] {
    const results: CollabApplyResult[] = []
    for (const op of Array.isArray(ops) ? ops : []) results.push(this.remoteOp(op, fromFp))
    return results
  }

  /** Só o dono atual pode mudar papéis; a mensagem chega autenticada pelo fio. */
  remoteRole(fromFp: string, fp: string, role: CollabRole): boolean {
    if (fromFp !== this.state.ownerFp || fromFp === this.myFp) return false
    if (!this.participants.includes(fromFp)) return false
    if (!this.participants.includes(fp) || fp === this.state.ownerFp) return false
    if (role !== 'editor' && role !== 'viewer') return false
    return setCollabRole(this.state, fromFp, fp, role)
  }

  /**
   * Operações escritas por este peer, para responder a um pedido de sync.
   * O remetente só reenvia o que ele próprio assinou; ninguém repassa autoria.
   */
  authoredSince(have: number): CollabOperation[] {
    const from = Number.isFinite(have) && have > 0 ? Math.floor(have) : 0
    return this.authored
      .filter((op) => op.lamport > from)
      .sort((a, b) => a.lamport - b.lamport || (a.author < b.author ? -1 : a.author > b.author ? 1 : 0))
  }

  authoredCount(): number {
    return this.authored.length
  }
}
