import { useEffect, useState } from 'react'
import { Icon, Icons } from '../../shared/icons'
import type { CallTile } from '../../services/callTiles'
import {
  applyMountedParticipantPlayback,
  getParticipantPlaybackSettings,
  MAX_PARTICIPANT_VOLUME,
  saveParticipantPlaybackSettings,
  volumeBoostSupported,
} from '../../services/callPlayback'
import { clampCallMenuPosition } from '../../services/callMenuLayout'
import type { CallMenuApp } from '../../services/callMenuApps'

export interface CallParticipantMenuPalette {
  panel: string
  border: string
  text: string
  muted: string
  heading: string
  accent: string
  red: string
}

export interface CallParticipantMenuProps {
  tile: CallTile
  x: number
  y: number
  callDeafened: boolean
  /** Vídeo oculto só neste aparelho. */
  videoOff: boolean
  isFriend: boolean
  servers: { id: string; name: string }[]
  apps: CallMenuApp[]
  palette: CallParticipantMenuPalette
  onClose: () => void
  onVideoOffChange: (next: boolean) => void
  onInviteToServer: (serverId: string) => Promise<void>
  onSendAppCommand: (message: string) => Promise<void>
  onRemoveFriend: () => Promise<void>
  onBlock: () => Promise<void>
}

type SoundSlot = 'voice' | 'screen' | 'fx'
type MenuView = 'root' | 'apps' | 'servers'

function readSounds(fp: string): Record<SoundSlot, { volume: number; muted: boolean }> {
  return {
    voice: getParticipantPlaybackSettings(`p:${fp}`),
    screen: getParticipantPlaybackSettings(`s:${fp}`),
    fx: getParticipantPlaybackSettings(`fx:${fp}`),
  }
}

function MenuRow({
  label,
  onClick,
  chevron,
  checked,
  danger,
  disabled,
  title,
  busy,
  palette: c,
}: {
  label: string
  onClick?: () => void
  chevron?: boolean
  checked?: boolean
  danger?: boolean
  disabled?: boolean
  title?: string
  busy?: boolean
  palette: CallParticipantMenuPalette
}) {
  const [hover, setHover] = useState(false)
  const ativo = !disabled && !busy
  const toggle = typeof checked === 'boolean'
  return (
    <button
      type="button"
      role={toggle ? 'menuitemcheckbox' : 'menuitem'}
      aria-checked={toggle ? checked : undefined}
      aria-haspopup={chevron ? 'menu' : undefined}
      aria-disabled={!ativo || undefined}
      disabled={!ativo}
      title={title}
      onClick={onClick}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      style={{
        width: '100%',
        minHeight: 34,
        display: 'flex',
        alignItems: 'center',
        gap: 8,
        padding: '6px 10px',
        border: 'none',
        borderRadius: 6,
        background: hover && ativo ? 'rgba(255,255,255,.08)' : 'transparent',
        color: danger ? c.red : c.text,
        opacity: disabled ? 0.45 : 1,
        cursor: ativo ? 'pointer' : 'default',
        fontSize: 13,
        fontWeight: 500,
        textAlign: 'left',
        lineHeight: 1.25,
      }}
    >
      <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
        {label}
      </span>
      {busy && <span style={{ fontSize: 10, color: c.muted }}>…</span>}
      {toggle && (
        <span
          aria-hidden
          style={{
            width: 16,
            height: 16,
            borderRadius: 4,
            border: `1.5px solid ${checked ? c.accent : c.muted}`,
            background: checked ? c.accent : 'transparent',
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            flexShrink: 0,
          }}
        >
          {checked && <Icon d={Icons.check} size={11} color="#fff" />}
        </span>
      )}
      {chevron && <span style={{ display: 'flex', color: c.muted, flexShrink: 0 }}><Icon d={Icons.chevronRight} size={14} /></span>}
    </button>
  )
}

export function CallParticipantMenu({
  tile,
  x,
  y,
  callDeafened,
  videoOff,
  isFriend,
  servers,
  apps,
  palette: c,
  onClose,
  onVideoOffChange,
  onInviteToServer,
  onSendAppCommand,
  onRemoveFriend,
  onBlock,
}: CallParticipantMenuProps) {
  const fp = tile.fp
  const chaves: Record<SoundSlot, string> = {
    voice: `p:${fp}`,
    screen: `s:${fp}`,
    fx: `fx:${fp}`,
  }
  const [snd, setSnd] = useState(() => readSounds(fp))
  const [view, setView] = useState<MenuView>('root')
  const [busy, setBusy] = useState<string | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [boostOk] = useState(() => volumeBoostSupported())
  const label = tile.nickname || fp.slice(0, 8)
  const alvoVolume: SoundSlot = tile.kind === 'screen' ? 'screen' : 'voice'
  const volume = snd[alvoVolume].volume
  const mutadoNoAlvo = snd[alvoVolume].muted
  const ignorado = videoOff && snd.voice.muted && snd.screen.muted && snd.fx.muted
  const pos = clampCallMenuPosition({ x, y })

  useEffect(() => {
    setSnd(readSounds(fp))
    setView('root')
    setErro(null)
    setBusy(null)
  }, [fp])

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation()
        onClose()
      }
    }
    const onResize = () => onClose()
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('resize', onResize)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('resize', onResize)
    }
  }, [onClose])

  function update(slot: SoundSlot, patch: { volume?: number; muted?: boolean }) {
    const next = saveParticipantPlaybackSettings(chaves[slot], patch)
    setSnd((cur) => ({ ...cur, [slot]: next }))
    applyMountedParticipantPlayback(chaves[slot], callDeafened, next)
  }

  function alternarIgnorar() {
    const ligar = !ignorado
    for (const slot of ['voice', 'screen', 'fx'] as SoundSlot[]) {
      update(slot, { muted: ligar })
    }
    onVideoOffChange(ligar)
  }

  async function executar(id: string, acao: () => Promise<void>) {
    setBusy(id)
    setErro(null)
    try {
      await acao()
      onClose()
    } catch (e: unknown) {
      setErro(String((e as { message?: string })?.message ?? e))
    } finally {
      setBusy(null)
    }
  }

  return (
    <div
      style={{ position: 'fixed', inset: 0, zIndex: 260 }}
      onContextMenu={(event) => event.preventDefault()}
      onPointerDown={(event) => event.stopPropagation()}
    >
      <div onClick={onClose} aria-hidden style={{ position: 'absolute', inset: 0 }} />
      <div
        role="menu"
        aria-label={`Opções de ${label}`}
        style={{
          position: 'fixed',
          left: pos.left,
          top: pos.top,
          width: 264,
          maxHeight: 'calc(100vh - 16px)',
          overflowY: 'auto',
          background: c.panel,
          border: `1px solid ${c.border}`,
          borderRadius: 10,
          boxShadow: '0 12px 34px rgba(0,0,0,.55)',
          padding: 6,
          color: c.text,
          display: 'flex',
          flexDirection: 'column',
          gap: 1,
        }}
      >
        {view === 'root' ? (
          <>
            <div style={{ padding: '6px 10px 4px' }}>
              <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 8 }}>
                <span style={{ fontSize: 12.5, fontWeight: 700, color: c.heading }}>
                  {tile.kind === 'screen' ? 'Volume da tela' : 'Volume do usuário'}
                </span>
                <span style={{ fontSize: 11, color: c.muted, fontVariantNumeric: 'tabular-nums' }}>{volume}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={MAX_PARTICIPANT_VOLUME}
                step={5}
                value={volume}
                aria-label={`Volume de ${label}`}
                aria-valuetext={`${volume}%`}
                onChange={(event) => update(alvoVolume, { volume: Number(event.target.value) })}
                style={{ display: 'block', width: '100%', marginTop: 6, accentColor: c.accent }}
              />
              <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 9.5, color: c.muted, marginTop: 1 }}>
                <span>0%</span>
                <span>100%</span>
                <span>{MAX_PARTICIPANT_VOLUME}%</span>
              </div>
              {volume > 100 && (
                <div style={{ fontSize: 10, color: boostOk ? '#f0b232' : c.muted, marginTop: 5, lineHeight: 1.4 }}>
                  {boostOk
                    ? 'Acima de 100% o som é amplificado e pode distorcer.'
                    : 'Nesta plataforma o áudio da chamada não amplifica acima de 100%.'}
                </div>
              )}
            </div>
            <div style={{ height: 1, background: c.border, margin: '4px 2px' }} />

            <MenuRow label="Apps" chevron palette={c} onClick={() => setView('apps')} />
            <MenuRow label="Silenciar" checked={mutadoNoAlvo} palette={c} onClick={() => update(alvoVolume, { muted: !mutadoNoAlvo })} />
            <MenuRow label="Silenciar efeitos sonoros" checked={snd.fx.muted} palette={c} onClick={() => update('fx', { muted: !snd.fx.muted })} />
            <MenuRow label="Desativar vídeo" checked={videoOff} palette={c} onClick={() => onVideoOffChange(!videoOff)} />
            <MenuRow
              label="Convidar para o servidor"
              chevron
              palette={c}
              onClick={() => setView('servers')}
            />
            <MenuRow
              label="Desfazer amizade"
              palette={c}
              disabled={!isFriend}
              title={isFriend ? `Remover ${label} dos amigos` : `${label} não está na sua lista de amigos`}
              onClick={() => {
                if (!isFriend) return
                if (!confirm(`Remover ${label} dos amigos?`)) return
                void executar('unfriend', onRemoveFriend)
              }}
            />
            <MenuRow
              label={ignorado ? 'Deixar de ignorar' : 'Ignorar'}
              palette={c}
              title="Oculta o vídeo e silencia voz, tela e efeitos só para você"
              onClick={alternarIgnorar}
            />
            <MenuRow
              label="Bloquear"
              danger
              palette={c}
              title={`Bloquear ${label}`}
              onClick={() => {
                if (!confirm(`Bloquear ${label}? Ele não consegue mais te achar e suas mensagens são rejeitadas.`)) return
                void executar('block', onBlock)
              }}
            />
          </>
        ) : view === 'apps' ? (
          <>
            <MenuRow label="‹ Apps" palette={c} onClick={() => setView('root')} />
            <div style={{ height: 1, background: c.border, margin: '4px 2px' }} />
            {apps.length === 0 ? (
              <div style={{ padding: '8px 10px 10px', fontSize: 12, color: c.muted, lineHeight: 1.5 }}>
                Nenhum app com comandos para esta pessoa neste servidor.
              </div>
            ) : (
              apps.map((app) => (
                <div key={app.id} style={{ display: 'flex', flexDirection: 'column' }}>
                  <div style={{ padding: '6px 10px 2px', fontSize: 10.5, fontWeight: 800, letterSpacing: 0.4, color: c.muted }}>
                    {app.name.toUpperCase()}
                  </div>
                  {app.commands.map((cmd) => (
                    <MenuRow
                      key={`${app.id}:${cmd.message}`}
                      label={cmd.label}
                      palette={c}
                      busy={busy === `${app.id}:${cmd.message}`}
                      onClick={() => void executar(`${app.id}:${cmd.message}`, () => onSendAppCommand(cmd.message))}
                    />
                  ))}
                </div>
              ))
            )}
          </>
        ) : (
          <>
            <MenuRow label="‹ Convidar para o servidor" palette={c} onClick={() => setView('root')} />
            <div style={{ height: 1, background: c.border, margin: '4px 2px' }} />
            {servers.length === 0 ? (
              <div style={{ padding: '8px 10px 10px', fontSize: 12, color: c.muted, lineHeight: 1.5 }}>
                Você não tem servidores para convidar.
              </div>
            ) : (
              servers.map((server) => (
                <MenuRow
                  key={server.id}
                  label={server.name}
                  palette={c}
                  busy={busy === `invite:${server.id}`}
                  onClick={() => void executar(`invite:${server.id}`, () => onInviteToServer(server.id))}
                />
              ))
            )}
          </>
        )}

        {erro && (
          <div role="alert" style={{ margin: '4px 6px 2px', padding: '6px 8px', borderRadius: 6, background: '#3a1d20', border: '1px solid #8a3238', color: '#ffb4b4', fontSize: 11, lineHeight: 1.4 }}>
            {erro}
          </div>
        )}
        {callDeafened && (
          <div style={{ margin: '2px 6px 4px', fontSize: 10.5, color: '#ff9c9c', lineHeight: 1.4 }}>
            Você está ensurdecido — o áudio continua mudo até desativar.
          </div>
        )}
      </div>
    </div>
  )
}

export default CallParticipantMenu
