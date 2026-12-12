import { useEffect, useMemo, useRef, useState } from 'react'

import { callManager } from '../../services/callManager'
import {
  COLLAB_BOARD_H,
  COLLAB_BOARD_W,
  clampBoardPoint,
  decodeStroke,
  encodeStroke,
  notePosition,
  strokeBounds,
  type CollabPoint,
} from '../../services/collabBoardModel'
import type { CollabObject, CollabObjectType } from '../../services/collabObjects'
import type { CollabView } from '../../services/callCollab'

export interface CollabBoardPalette {
  panel: string
  input: string
  border: string
  text: string
  muted: string
  heading: string
  accent: string
  green: string
  red: string
}

export interface CollabBoardProps {
  open: boolean
  onClose: () => void
  palette: CollabBoardPalette
  compact?: boolean
}

const tipoLabel: Record<CollabObjectType, string> = {
  whiteboard: 'traço',
  note: 'nota',
  diagram: 'diagrama',
  panel: 'painel',
}

function corDoAutor(author: string): string {
  let h = 0
  for (let i = 0; i < author.length; i++) h = (h * 31 + author.charCodeAt(i)) % 360
  return `hsl(${h} 70% 62%)`
}

function pontosDoObjeto(o: CollabObject): string {
  return decodeStroke(o.data).map((p) => `${p.x},${p.y}`).join(' ')
}

function NoteCard({
  nota,
  view,
  palette,
  onError,
}: {
  nota: CollabObject
  view: CollabView
  palette: CollabBoardPalette
  onError: (msg: string | null) => void
}) {
  const [texto, setTexto] = useState(nota.data)
  const [arrastando, setArrastando] = useState(false)
  const [pos, setPos] = useState({ x: nota.x, y: nota.y })
  const posRef = useRef({ x: nota.x, y: nota.y })
  const inicio = useRef<{ px: number; py: number; x: number; y: number } | null>(null)

  useEffect(() => {
    setTexto(nota.data)
    setPos({ x: nota.x, y: nota.y })
    posRef.current = { x: nota.x, y: nota.y }
  }, [nota.data, nota.x, nota.y, nota.lamport])

  const meu = nota.author === view.myFp
  const podeApagar = view.canWrite && (meu || view.myRole === 'owner')
  const podeEditar = view.canWrite

  const mover = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!inicio.current) return
    const pai = e.currentTarget.parentElement?.getBoundingClientRect()
    if (!pai || pai.width <= 0 || pai.height <= 0) return
    const dx = ((e.clientX - inicio.current.px) / pai.width) * COLLAB_BOARD_W
    const dy = ((e.clientY - inicio.current.py) / pai.height) * COLLAB_BOARD_H
    const p = clampBoardPoint(inicio.current.x + dx, inicio.current.y + dy)
    posRef.current = p
    setPos(p)
  }

  return (
    <div
      data-testid={`collab-note-${nota.id}`}
      style={{
        position: 'absolute',
        left: `${(pos.x / COLLAB_BOARD_W) * 100}%`,
        top: `${(pos.y / COLLAB_BOARD_H) * 100}%`,
        width: `${(nota.w / COLLAB_BOARD_W) * 100}%`,
        minWidth: 118,
        maxWidth: 260,
        background: palette.input,
        border: `1px solid ${nota.type === 'panel' ? palette.accent : palette.border}`,
        borderRadius: 8,
        boxShadow: '0 2px 10px rgba(0,0,0,.18)',
        overflow: 'hidden',
      }}
    >
      <div
        title={podeEditar ? 'Arraste para mover' : 'Sem permissão para mover'}
        onPointerDown={(e) => {
          if (!podeEditar) return
          e.preventDefault()
          inicio.current = { px: e.clientX, py: e.clientY, x: pos.x, y: pos.y }
          setArrastando(true)
          try { e.currentTarget.setPointerCapture(e.pointerId) } catch {  }
        }}
        onPointerMove={(e) => { if (arrastando) mover(e) }}
        onPointerUp={() => {
          if (!arrastando) return
          setArrastando(false)
          inicio.current = null
          const fim = posRef.current
          if (fim.x !== nota.x || fim.y !== nota.y) {
            const r = callManager.collabMove(nota.id, fim.x, fim.y)
            if (!r.ok) onError(r.reason ?? 'não foi possível mover')
          }
        }}
        onPointerCancel={() => {
          setArrastando(false)
          inicio.current = null
          posRef.current = { x: nota.x, y: nota.y }
          setPos({ x: nota.x, y: nota.y })
        }}
        style={{ cursor: podeEditar ? 'grab' : 'default', padding: '2px 6px', fontSize: 9, fontWeight: 800, color: palette.muted, background: palette.panel, display: 'flex', justifyContent: 'space-between', gap: 4 }}
      >
        <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{tipoLabel[nota.type]} · {nota.author.slice(0, 6)}</span>
        <span>{nota.deleted ? '' : `v${nota.version}`}</span>
      </div>
      <textarea
        aria-label={`Conteúdo da ${tipoLabel[nota.type]} de ${nota.author.slice(0, 6)}`}
        value={texto}
        readOnly={!podeEditar}
        maxLength={view.limits.maxDataChars}
        onChange={(e) => setTexto(e.target.value)}
        onBlur={() => {
          if (!podeEditar || texto === nota.data) return
          const r = callManager.collabUpdate(nota.id, { data: texto })
          if (!r.ok) onError(r.reason ?? 'não foi possível salvar')
        }}
        style={{ width: '100%', minHeight: 54, resize: 'vertical', background: 'transparent', color: palette.text, border: 'none', outline: 'none', padding: '5px 7px', fontSize: 11.5, fontFamily: 'inherit', boxSizing: 'border-box' }}
      />
      {podeApagar && (
        <div style={{ display: 'flex', justifyContent: 'flex-end', padding: '0 4px 4px' }}>
          <button
            type="button"
            aria-label={`Apagar ${tipoLabel[nota.type]} de ${nota.author.slice(0, 6)}`}
            onClick={() => {
              const r = callManager.collabDelete(nota.id)
              if (!r.ok) onError(r.reason ?? 'não foi possível apagar')
            }}
            style={{ background: 'transparent', color: palette.red, border: `1px solid ${palette.red}55`, borderRadius: 5, fontSize: 9, fontWeight: 800, padding: '1px 6px', cursor: 'pointer' }}
          >apagar</button>
        </div>
      )}
    </div>
  )
}

export default function CollabBoard({ open, onClose, palette, compact }: CollabBoardProps) {
  const [view, setView] = useState<CollabView | null>(() => callManager.getCollabView())
  const [aba, setAba] = useState<'quadro' | 'notas'>('quadro')
  const [erro, setErro] = useState<string | null>(null)
  const [traco, setTraco] = useState<CollabPoint[]>([])
  const [tipoNovo, setTipoNovo] = useState<CollabObjectType>('note')
  const [textoNovo, setTextoNovo] = useState('')
  const desenhando = useRef(false)

  useEffect(() => callManager.subscribeCollab(setView), [])

  const tracos = useMemo(() => (view?.objects ?? []).filter((o) => o.type === 'whiteboard'), [view])
  const notas = useMemo(() => (view?.objects ?? []).filter((o) => o.type !== 'whiteboard'), [view])
  const meusTracos = useMemo(() => tracos.filter((o) => o.author === view?.myFp), [tracos, view?.myFp])

  if (!open) return null
  if (!view) {
    return (
      <div data-testid="collab-board" style={{ display: 'flex', alignItems: 'center', gap: 6, padding: 8, border: `1px solid ${palette.border}`, borderRadius: 8, background: palette.panel, color: palette.muted, fontSize: 11 }}>
        <span style={{ flex: 1 }}>O quadro fica disponível durante a chamada.</span>
        <button type="button" onClick={onClose} aria-label="Fechar quadro" style={{ background: 'transparent', color: palette.muted, border: `1px solid ${palette.border}`, borderRadius: 6, padding: '2px 8px', fontSize: 10.5, cursor: 'pointer' }}>✕</button>
      </div>
    )
  }

  const podeEscrever = view.canWrite
  const limite = view.limits.maxObjects

  const ponto = (e: React.PointerEvent<SVGSVGElement>): CollabPoint => {
    const r = e.currentTarget.getBoundingClientRect()
    return clampBoardPoint(
      ((e.clientX - r.left) / Math.max(1, r.width)) * COLLAB_BOARD_W,
      ((e.clientY - r.top) / Math.max(1, r.height)) * COLLAB_BOARD_H,
    )
  }

  const finalizarTraco = () => {
    desenhando.current = false
    if (traco.length < 2 || !podeEscrever) {
      setTraco([])
      return
    }
    const bounds = strokeBounds(traco)
    const r = callManager.collabCreate('whiteboard', {
      data: encodeStroke(traco),
      ...bounds,
    })
    if (!r.ok) setErro(r.reason ?? 'não foi possível enviar o traço')
    else setErro(null)
    setTraco([])
  }

  const adicionarNota = () => {
    if (!view || !textoNovo.trim()) return
    const pos = notePosition(notas.length)
    const r = callManager.collabCreate(tipoNovo, {
      data: textoNovo.slice(0, view.limits.maxDataChars),
      ...pos,
      w: tipoNovo === 'panel' ? 260 : 220,
      h: tipoNovo === 'panel' ? 100 : 130,
    })
    if (!r.ok) setErro(r.reason ?? 'não foi possível criar')
    else {
      setErro(null)
      setTextoNovo('')
    }
  }

  return (
    <div data-testid="collab-board" style={{ display: 'flex', flexDirection: 'column', gap: 6, minHeight: 0 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
        <strong style={{ fontSize: 12, color: palette.heading }}>Quadro da chamada</strong>
        <span style={{ fontSize: 10, color: palette.muted }}>
          {view.objects.length}/{limite} objetos · seu papel: {view.myRole === 'owner' ? 'dono' : view.myRole === 'editor' ? 'editor' : 'leitor'}
        </span>
        <span style={{ flex: 1 }} />
        <button type="button" onClick={() => setAba('quadro')} aria-pressed={aba === 'quadro'} style={{ background: aba === 'quadro' ? palette.accent : palette.input, color: aba === 'quadro' ? '#fff' : palette.text, border: `1px solid ${palette.border}`, borderRadius: 6, padding: '3px 9px', fontSize: 10.5, fontWeight: 800, cursor: 'pointer' }}>Quadro</button>
        <button type="button" onClick={() => setAba('notas')} aria-pressed={aba === 'notas'} style={{ background: aba === 'notas' ? palette.accent : palette.input, color: aba === 'notas' ? '#fff' : palette.text, border: `1px solid ${palette.border}`, borderRadius: 6, padding: '3px 9px', fontSize: 10.5, fontWeight: 800, cursor: 'pointer' }}>Notas</button>
        <button type="button" onClick={onClose} aria-label="Fechar quadro" style={{ background: 'transparent', color: palette.muted, border: `1px solid ${palette.border}`, borderRadius: 6, padding: '3px 8px', fontSize: 10.5, fontWeight: 800, cursor: 'pointer' }}>✕</button>
      </div>

      {view.myRole === 'owner' && view.participants.length > 1 && (
        <details style={{ fontSize: 10, color: palette.muted }}>
          <summary style={{ cursor: 'pointer', fontWeight: 700 }}>Permissões</summary>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', paddingTop: 4 }}>
            {view.participants.filter((fp) => fp !== view.ownerFp).map((fp) => (
              <label key={fp} style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
                <span>{fp.slice(0, 6)}</span>
                <select
                  aria-label={`Papel de ${fp.slice(0, 6)}`}
                  value={view.roles[fp] === 'viewer' ? 'viewer' : 'editor'}
                  onChange={(e) => {
                    const r = callManager.collabSetRole(fp, e.target.value === 'viewer' ? 'viewer' : 'editor')
                    if (!r.ok) setErro(r.reason ?? 'não foi possível mudar o papel')
                  }}
                  style={{ background: palette.input, color: palette.text, border: `1px solid ${palette.border}`, borderRadius: 4, fontSize: 9.5 }}
                >
                  <option value="editor">editor</option>
                  <option value="viewer">leitor</option>
                </select>
              </label>
            ))}
          </div>
        </details>
      )}

      {aba === 'quadro' && (
        <div style={{ position: 'relative', border: `1px solid ${palette.border}`, borderRadius: 8, overflow: 'hidden', background: palette.panel }}>
          <svg
            data-testid="collab-whiteboard"
            viewBox={`0 0 ${COLLAB_BOARD_W} ${COLLAB_BOARD_H}`}
            preserveAspectRatio="none"
            style={{ display: 'block', width: '100%', height: compact ? 150 : 220, touchAction: 'none', cursor: podeEscrever ? 'crosshair' : 'default' }}
            onPointerDown={(e) => {
              if (!podeEscrever) return
              e.preventDefault()
              desenhando.current = true
              try { e.currentTarget.setPointerCapture(e.pointerId) } catch {  }
              setTraco([ponto(e)])
            }}
            onPointerMove={(e) => {
              if (!desenhando.current || !podeEscrever) return
              const p = ponto(e)
              setTraco((atual) => {
                const anterior = atual[atual.length - 1]
                if (anterior && Math.abs(anterior.x - p.x) + Math.abs(anterior.y - p.y) < 3) return atual
                return [...atual, p].slice(-80)
              })
            }}
            onPointerUp={finalizarTraco}
            onPointerCancel={() => { desenhando.current = false; setTraco([]) }}
          >
            {tracos.map((o) => {
              const pontos = pontosDoObjeto(o)
              return pontos ? (
                <polyline
                  key={o.id}
                  points={pontos}
                  fill="none"
                  stroke={corDoAutor(o.author)}
                  strokeWidth={2}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  vectorEffect="non-scaling-stroke"
                />
              ) : null
            })}
            {traco.length > 1 && (
              <polyline points={traco.map((p) => `${p.x},${p.y}`).join(' ')} fill="none" stroke={corDoAutor(view.myFp)} strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
            )}
          </svg>
          {!podeEscrever && (
            <div style={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', justifyContent: 'center', background: 'rgba(0,0,0,.25)', color: '#fff', fontSize: 11, fontWeight: 700 }}>
              somente leitura
            </div>
          )}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '3px 6px', fontSize: 9.5, color: palette.muted }}>
            <span>{podeEscrever ? 'desenhe com o mouse ou o dedo' : 'o dono da chamada deixou você como leitor'}</span>
            <span style={{ flex: 1 }} />
            {podeEscrever && meusTracos.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  for (const o of meusTracos) callManager.collabDelete(o.id)
                  setErro(null)
                }}
                style={{ background: 'transparent', border: `1px solid ${palette.border}`, color: palette.muted, borderRadius: 5, fontSize: 9, padding: '1px 6px', cursor: 'pointer' }}
              >limpar meus traços</button>
            )}
          </div>
        </div>
      )}

      {aba === 'notas' && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
          <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
            <select aria-label="Tipo do objeto" value={tipoNovo} onChange={(e) => setTipoNovo(e.target.value as CollabObjectType)} disabled={!podeEscrever} style={{ background: palette.input, color: palette.text, border: `1px solid ${palette.border}`, borderRadius: 6, fontSize: 10.5 }}>
              <option value="note">nota</option>
              <option value="panel">painel</option>
              <option value="diagram">diagrama</option>
            </select>
            <input
              aria-label="Texto do novo objeto"
              value={textoNovo}
              maxLength={view.limits.maxDataChars}
              disabled={!podeEscrever}
              onChange={(e) => setTextoNovo(e.target.value)}
              onKeyDown={(e) => { if (e.key === 'Enter') adicionarNota() }}
              placeholder="texto compartilhado…"
              style={{ flex: 1, minWidth: 110, background: palette.input, color: palette.text, border: `1px solid ${palette.border}`, borderRadius: 6, padding: '5px 7px', fontSize: 11 }}
            />
            <button type="button" onClick={adicionarNota} disabled={!podeEscrever || !textoNovo.trim()} style={{ background: palette.green, color: '#fff', border: 'none', borderRadius: 6, padding: '5px 10px', fontSize: 10.5, fontWeight: 800, cursor: podeEscrever && textoNovo.trim() ? 'pointer' : 'not-allowed', opacity: podeEscrever && textoNovo.trim() ? 1 : 0.5 }}>adicionar</button>
          </div>
          <div data-testid="collab-notes" style={{ position: 'relative', height: compact ? 180 : 260, border: `1px solid ${palette.border}`, borderRadius: 8, background: palette.panel, overflow: 'auto' }}>
            {notas.length === 0 && (
              <div style={{ padding: 10, fontSize: 11, color: palette.muted }}>Nenhuma nota ainda. Só entra o que alguém escrever aqui — mensagens não viram objeto.</div>
            )}
            {notas.map((nota) => (
              <NoteCard key={nota.id} nota={nota} view={view} palette={palette} onError={setErro} />
            ))}
          </div>
        </div>
      )}

      {erro && <div role="status" style={{ fontSize: 10, color: palette.red }}>{erro}</div>}
    </div>
  )
}
