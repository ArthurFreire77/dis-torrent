export const CALL_MENU_WIDTH = 264
export const CALL_MENU_ESTIMATED_HEIGHT = 420

export interface CallMenuPoint {
  x: number
  y: number
}

export interface CallMenuRect {
  left: number
  top: number
}

/**
 * Mantém o menu dentro da janela: perto da borda direita/inferior ele abre
 * para o lado oposto ao cursor em vez de sair da tela.
 */
export function clampCallMenuPosition(
  point: CallMenuPoint,
  options: {
    width?: number
    height?: number
    viewportWidth?: number
    viewportHeight?: number
    margin?: number
  } = {},
): CallMenuRect {
  const width = options.width ?? CALL_MENU_WIDTH
  const height = options.height ?? CALL_MENU_ESTIMATED_HEIGHT
  const viewportWidth = options.viewportWidth ?? (typeof window !== 'undefined' ? window.innerWidth : 1024)
  const viewportHeight = options.viewportHeight ?? (typeof window !== 'undefined' ? window.innerHeight : 768)
  const margin = options.margin ?? 8

  const maxLeft = Math.max(margin, viewportWidth - width - margin)
  const maxTop = Math.max(margin, viewportHeight - height - margin)
  const x = Number.isFinite(point.x) ? point.x : margin
  const y = Number.isFinite(point.y) ? point.y : margin

  return {
    left: Math.round(Math.min(Math.max(margin, x), maxLeft)),
    top: Math.round(Math.min(Math.max(margin, y), maxTop)),
  }
}
