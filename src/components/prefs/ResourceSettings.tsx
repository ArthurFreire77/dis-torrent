// Recursos do dispositivo (DI 12). Mostra só sensor observado; CPU/RAM/disco
// vêm do host e bateria/online da WebView quando existem.
import { useCallback, useEffect, useState } from 'react'
import { services } from '../../services'
import { applyResourcePolicy } from '../../services/resourceMonitor'
import type { ResourceStatus } from '../../services/models'
import {
  MAX_OPS_OPTIONS,
  loadColor,
  loadLabel,
  policySummary,
  resourceRows,
} from '../../services/resourceView'

type BatteryLike = { level: number; charging: boolean }

async function webViewBattery(): Promise<{
  batteryPct: number | null
  batteryCharging: boolean | null
}> {
  const nav = navigator as Navigator & {
    getBattery?: () => Promise<BatteryLike>
  }
  if (!nav.getBattery) return { batteryPct: null, batteryCharging: null }
  try {
    const b = await nav.getBattery()
    return {
      batteryPct: Number.isFinite(b.level) ? b.level * 100 : null,
      batteryCharging: typeof b.charging === 'boolean' ? b.charging : null,
    }
  } catch {
    return { batteryPct: null, batteryCharging: null }
  }
}

export function ResourceSettings({
  inputBg,
  borderColor,
  text,
  muted,
  accent,
}: {
  inputBg: string
  borderColor: string
  text: string
  muted: string
  accent: string
}) {
  const [status, setStatus] = useState<ResourceStatus | null>(null)
  const [disponivel, setDisponivel] = useState(true)
  const [erro, setErro] = useState<string | null>(null)
  const [aviso, setAviso] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [hospedarReplicas, setHospedarReplicas] = useState<boolean | null>(null)

  const sondar = useCallback(async () => {
    if (!services.resourceProbe) {
      setDisponivel(false)
      return
    }
    try {
      const bat = await webViewBattery()
      const s = await services.resourceProbe({
        online: typeof navigator.onLine === 'boolean' ? navigator.onLine : null,
        ...bat,
      })
      if (services.storageReplicaTransferAcceptGet) {
        setHospedarReplicas(await services.storageReplicaTransferAcceptGet())
      }
      setStatus(s)
      setErro(null)
      setDisponivel(true)
    } catch (e) {
      setErro(String((e as Error)?.message ?? e))
    }
  }, [])

  useEffect(() => {
    void sondar()
    const t = setInterval(() => void sondar(), 20000)
    return () => clearInterval(t)
  }, [sondar])

  const aplicar = async (maxOps: number | null, pause: boolean | null) => {
    if (!services.resourceSetLimits) return
    setBusy(true)
    setErro(null)
    setAviso(null)
    try {
      const s = await services.resourceSetLimits(maxOps, pause)
      setStatus(s)
      applyResourcePolicy(s.policy)
      setAviso('Limites aplicados.')
    } catch (e) {
      setErro(String((e as Error)?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  const aplicarHospedagem = async (enabled: boolean) => {
    if (!services.storageReplicaTransferAcceptSet) return
    setBusy(true)
    setErro(null)
    setAviso(null)
    try {
      setHospedarReplicas(await services.storageReplicaTransferAcceptSet(enabled))
      setAviso(enabled ? 'Hospedagem de réplicas cifradas ativada.' : 'Hospedagem de réplicas desativada.')
    } catch (e) {
      setErro(String((e as Error)?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  if (!disponivel) {
    return (
      <div data-testid="resource-settings" style={{ fontSize: 12, color: muted }}>
        Gerenciador de recursos disponível só no app nativo.
      </div>
    )
  }

  const policy = status?.policy
  const rows = resourceRows(status?.sample ?? null)
  const card: React.CSSProperties = {
    background: inputBg,
    border: `1px solid ${borderColor}`,
    borderRadius: 10,
    padding: '12px 14px',
    marginBottom: 12,
  }
  const head: React.CSSProperties = {
    fontSize: 10,
    fontWeight: 800,
    letterSpacing: 1,
    color: muted,
    marginBottom: 8,
  }

  return (
    <div data-testid="resource-settings">
      <div style={head}>RECURSOS DO DISPOSITIVO</div>
      <div style={card}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
          <span style={{ fontSize: 12, fontWeight: 800, color: text }}>Carga</span>
          <span style={{ fontSize: 12, fontWeight: 800, color: policy ? loadColor(policy.load) : muted }}>
            {policy ? loadLabel(policy.load) : '—'}
          </span>
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))', gap: 8 }}>
          {rows.map((r) => (
            <div key={r.id} style={{ fontSize: 12 }}>
              <div style={{ color: muted, fontSize: 10, fontWeight: 700, letterSpacing: 0.5 }}>
                {r.label.toUpperCase()}
              </div>
              <div style={{ color: text }}>{r.value}</div>
            </div>
          ))}
        </div>
        {!rows.length && (
          <div style={{ fontSize: 12, color: muted }}>
            Nenhum sensor respondeu ainda. A primeira leitura de CPU aparece na próxima medição.
          </div>
        )}
        <div style={{ fontSize: 11, color: muted, marginTop: 10 }}>{policySummary(policy ?? {
          load: 'normal' as const,
          sync_interval_multiplier: 1,
          max_transfers: 4,
          discovery_enabled: true,
          background_paused: false,
        })}</div>
      </div>

      <div style={card}>
        <div style={{ fontSize: 12, fontWeight: 800, color: text, marginBottom: 8 }}>
          Limites manuais
        </div>
        <label style={{ display: 'block', fontSize: 11, color: muted, marginBottom: 4 }}>
          Operações simultâneas máximas
        </label>
        <select
          value={status?.limits.max_concurrent_ops ?? ''}
          disabled={busy || !status}
          onChange={(e) =>
            void aplicar(e.target.value === '' ? null : Number(e.target.value), status?.limits.pause_background ?? null)
          }
          style={{
            background: inputBg,
            border: `1px solid ${borderColor}`,
            color: text,
            borderRadius: 8,
            padding: '7px 9px',
            fontSize: 12,
            marginBottom: 10,
          }}
        >
          {MAX_OPS_OPTIONS.map((v) => (
            <option key={v ?? 'auto'} value={v ?? ''}>
              {v === null ? 'Automático' : v}
            </option>
          ))}
        </select>
        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12, color: text }}>
          <input
            type="checkbox"
            checked={status?.limits.pause_background === true}
            disabled={busy || !status}
            onChange={(e) => void aplicar(status?.limits.max_concurrent_ops ?? null, e.target.checked)}
          />
          Pausar descoberta e tarefas de fundo
        </label>
        <div style={{ fontSize: 11, color: muted, marginTop: 8 }}>
          A consistência dos dados continua; só o trabalho em segundo plano desacelera.
        </div>
      </div>
      <div style={card}>
        <div style={{ fontSize: 12, fontWeight: 800, color: text, marginBottom: 8 }}>
          Hospedagem de réplicas
        </div>
        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12, color: text }}>
          <input
            type="checkbox"
            checked={hospedarReplicas === true}
            disabled={busy || hospedarReplicas === null}
            onChange={(e) => void aplicarHospedagem(e.target.checked)}
          />
          Hospedar réplicas cifradas de amigos aceitos
        </label>
        <div style={{ fontSize: 11, color: muted, marginTop: 8 }}>
          O aparelho guarda só ciphertext e não consegue abrir o conteúdo. A hospedagem
          respeita o orçamento do Storage Guard e fica desligada por padrão.
        </div>
      </div>
      {erro && <div style={{ fontSize: 11, color: '#ff9c9c' }}>{erro}</div>}
      {aviso && <div style={{ fontSize: 11, color: accent }}>{aviso}</div>}
    </div>
  )
}
