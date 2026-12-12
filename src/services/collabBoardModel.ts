// Geometria do quadro colaborativo (DI Parte 17.2), pura para testar no Node.
// Coordenadas normalizadas 1000x600; o SVG do app usa o mesmo viewBox.

export const COLLAB_BOARD_W = 1000
export const COLLAB_BOARD_H = 600
export const COLLAB_MAX_STROKE_POINTS = 80
export const COLLAB_MAX_STROKE_CHARS = 2000

export interface CollabPoint {
  x: number
  y: number
}

export interface CollabBounds {
  x: number
  y: number
  w: number
  h: number
}

const numero = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v)

export function clampBoardPoint(x: number, y: number): CollabPoint {
  const limiteX = numero(x) ? Math.max(0, Math.min(COLLAB_BOARD_W, x)) : 0
  const limiteY = numero(y) ? Math.max(0, Math.min(COLLAB_BOARD_H, y)) : 0
  return { x: Math.round(limiteX), y: Math.round(limiteY) }
}

/** Serializa poucos pontos, sem estourar o limite de conteúdo da operação. */
export function encodeStroke(points: CollabPoint[]): string {
  const limpos: CollabPoint[] = []
  for (const p of Array.isArray(points) ? points : []) {
    if (!p || !numero(p.x) || !numero(p.y)) continue
    const q = clampBoardPoint(p.x, p.y)
    const anterior = limpos[limpos.length - 1]
    if (anterior && anterior.x === q.x && anterior.y === q.y) continue
    limpos.push(q)
    if (limpos.length >= COLLAB_MAX_STROKE_POINTS) break
  }
  let data = JSON.stringify(limpos.map((p) => [p.x, p.y]))
  while (data.length > COLLAB_MAX_STROKE_CHARS && limpos.length > 2) {
    limpos.splice(1, 1)
    data = JSON.stringify(limpos.map((p) => [p.x, p.y]))
  }
  return data
}

export function decodeStroke(data: unknown): CollabPoint[] {
  if (typeof data !== 'string' || data.length === 0 || data.length > COLLAB_MAX_STROKE_CHARS * 2) {
    return []
  }
  let parsed: any = null
  try {
    parsed = JSON.parse(data)
  } catch {
    return []
  }
  if (!Array.isArray(parsed)) return []
  const out: CollabPoint[] = []
  for (const item of parsed.slice(0, COLLAB_MAX_STROKE_POINTS)) {
    if (!Array.isArray(item) || item.length < 2) continue
    const [x, y] = item
    if (!numero(x) || !numero(y)) continue
    if (x < 0 || y < 0 || x > COLLAB_BOARD_W || y > COLLAB_BOARD_H) continue
    out.push({ x, y })
  }
  return out
}

export function strokeBounds(points: CollabPoint[]): CollabBounds {
  let minX = COLLAB_BOARD_W
  let minY = COLLAB_BOARD_H
  let maxX = 0
  let maxY = 0
  for (const p of Array.isArray(points) ? points : []) {
    if (!p || !numero(p.x) || !numero(p.y)) continue
    minX = Math.min(minX, p.x)
    minY = Math.min(minY, p.y)
    maxX = Math.max(maxX, p.x)
    maxY = Math.max(maxY, p.y)
  }
  if (minX > maxX || minY > maxY) return { x: 0, y: 0, w: 1, h: 1 }
  return {
    x: Math.max(0, Math.floor(minX)),
    y: Math.max(0, Math.floor(minY)),
    w: Math.max(1, Math.ceil(maxX - minX)),
    h: Math.max(1, Math.ceil(maxY - minY)),
  }
}

/** Posições em grade para notas novas, dentro do quadro. */
export function notePosition(index: number): CollabPoint {
  const i = Number.isInteger(index) && index > 0 ? index : 0
  return {
    x: 16 + (i % 3) * 320,
    y: 16 + Math.floor(i / 3) * 150,
  }
}
