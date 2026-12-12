// Configurações de armazenamento e dispositivos (Partes 7.1, 7.2 e 15).
// Só mostra o que o backend responde; nada é prometido sem estado real.
import { useCallback, useEffect, useState } from 'react'
import { services } from '../../services'
import type { DeviceView, StorageContributionView, StorageGuardView } from '../../services/models'
import {
  CONTRIBUTION_MAX_GB,
  CONTRIBUTION_MIN_GB,
  clampContributionGb,
  contributionLabel,
  deviceStateLabel,
  formatBytes,
  guardPressure,
  shortDeviceId,
  sortDevices,
  utilizationPercent,
} from '../../services/storageView'

const PRESETS = [1, 2, 5, 10] as const

function messageOf(e: unknown): string {
  return String((e as { message?: string })?.message ?? e)
}

export function StorageDeviceSettings({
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
  const [contribution, setContribution] = useState<StorageContributionView | null>(null)
  const [guard, setGuard] = useState<StorageGuardView | null>(null)
  const [devices, setDevices] = useState<DeviceView[]>([])
  const [self, setSelf] = useState<DeviceView | null>(null)
  const [selfName, setSelfName] = useState('')
  const [erro, setErro] = useState<string | null>(null)
  const [aviso, setAviso] = useState<string | null>(null)
  const [carregando, setCarregando] = useState(true)
  const [disponivel, setDisponivel] = useState(true)

  const carregar = useCallback(async () => {
    if (!services.storageContributionGet || !services.devicesList) {
      setDisponivel(false)
      setCarregando(false)
      return
    }
    setErro(null)
    try {
      const [c, g, d, s] = await Promise.all([
        services.storageContributionGet().catch(() => null),
        services.storageGuardStatus?.().catch(() => null) ?? Promise.resolve(null),
        services.devicesList().catch(() => [] as DeviceView[]),
        services.deviceSelfGet?.().catch(() => null) ?? Promise.resolve(null),
      ])
      setContribution(c)
      setGuard(g)
      setDevices(d)
      setSelf(s)
    } catch (e) {
      setErro(messageOf(e))
    } finally {
      setCarregando(false)
    }
  }, [])

  useEffect(() => {
    void carregar()
  }, [carregar])

  const salvarContribuicao = async (gb: number) => {
    if (!services.storageContributionSet) return
    setErro(null)
    setAviso(null)
    try {
      const aplicado = await services.storageContributionSet(clampContributionGb(gb))
      setContribution(aplicado)
      setAviso(`Contribuição ajustada para ${contributionLabel(aplicado)}.`)
      const g = await services.storageGuardStatus?.().catch(() => null)
      if (g) setGuard(g)
    } catch (e) {
      setErro(messageOf(e))
    }
  }

  const registrarEste = async () => {
    if (!services.deviceSelfEnsure) return
    setErro(null)
    setAviso(null)
    try {
      const d = await services.deviceSelfEnsure(selfName.trim() || 'este aparelho')
      setSelf(d)
      setDevices(await services.devicesList?.() ?? [])
      setAviso('Este aparelho entrou no registro da conta.')
    } catch (e) {
      setErro(messageOf(e))
    }
  }

  const revogar = async (d: DeviceView) => {
    if (!services.deviceRevoke) return
    if (!window.confirm(`Revogar "${d.name}"? O aparelho perde a autorização e não volta sozinho.`)) return
    setErro(null)
    try {
      await services.deviceRevoke(d.device_id, 'revogado pelo dono')
      await carregar()
    } catch (e) {
      setErro(messageOf(e))
    }
  }

  const remover = async (d: DeviceView) => {
    if (!services.deviceRemove) return
    if (!window.confirm(`Remover "${d.name}" do registro? Só faça isso com um aparelho já revogado.`)) return
    setErro(null)
    try {
      await services.deviceRemove(d.device_id)
      await carregar()
    } catch (e) {
      setErro(messageOf(e))
    }
  }

  const head: React.CSSProperties = {
    fontSize: 10,
    fontWeight: 800,
    letterSpacing: 1,
    color: muted,
    marginBottom: 8,
  }
  const card: React.CSSProperties = {
    background: inputBg,
    border: `1px solid ${borderColor}`,
    borderRadius: 10,
    padding: '12px 14px',
    marginBottom: 12,
  }
  const botao = (primario = false): React.CSSProperties => ({
    background: primario ? accent : 'transparent',
    border: `1px solid ${primario ? accent : borderColor}`,
    color: primario ? '#fff' : text,
    borderRadius: 8,
    padding: '8px 12px',
    fontSize: 12,
    fontWeight: 800,
    cursor: 'pointer',
  })

  if (!disponivel) {
    return (
      <div style={{ fontSize: 11, color: muted, lineHeight: 1.55 }}>
        Contribuição de armazenamento e registro de dispositivos só existem no app nativo.
      </div>
    )
  }

  const pct = utilizationPercent(guard)
  const pressao = guardPressure(guard)
  const corPressao = pressao === 'cheio' ? '#ff9c9c' : pressao === 'atencao' ? '#f0b232' : accent
  const ordenados = sortDevices(devices, self?.device_id)

  return (
    <div data-testid="storage-device-settings">
      <div style={head}>ARMAZENAMENTO — CONTRIBUIÇÃO</div>
      <div style={card}>
        <div style={{ fontSize: 11, color: muted, lineHeight: 1.55, marginBottom: 10 }}>
          Quanto deste aparelho o app pode usar para ajudar a guardar conteúdo da rede. A réplica é
          opcional e nunca apaga a última cópia conhecida.
        </div>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', marginBottom: 10 }}>
          {PRESETS.map((gb) => (
            <button
              key={gb}
              type="button"
              aria-pressed={contribution?.configured === true && contribution.gb === gb}
              disabled={carregando}
              onClick={() => void salvarContribuicao(gb)}
              style={botao(contribution?.configured === true && contribution.gb === gb)}
            >
              {gb} GB
            </button>
          ))}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
          <span style={{ fontSize: 12, color: text }}>
            Atual: <strong>{contributionLabel(contribution)}</strong>
          </span>
          {contribution && (
            <span style={{ fontSize: 11, color: muted }}>
              mínimo {CONTRIBUTION_MIN_GB} GB • máximo {CONTRIBUTION_MAX_GB} GB
            </span>
          )}
        </div>
      </div>

      <div style={head}>USO E QUOTAS</div>
      <div style={card}>
        {!guard ? (
          <div style={{ fontSize: 11, color: muted }}>Sem leitura do Storage Guard neste backend.</div>
        ) : (
          <>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 12, color: text, marginBottom: 6 }}>
              <span>Em uso (catálogo remoto + próprio)</span>
              <strong style={{ color: corPressao }}>{pct === null ? 'sem orçamento' : `${pct}%`}</strong>
            </div>
            <div style={{ height: 8, background: `${borderColor}88`, borderRadius: 99, overflow: 'hidden', marginBottom: 10 }}>
              <div style={{ width: `${pct ?? 0}%`, height: '100%', background: corPressao }} />
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 8 }}>
              <div style={{ fontSize: 11, color: muted }}>Remoto: <strong style={{ color: text }}>{formatBytes(guard.remote_used_bytes)}</strong></div>
              <div style={{ fontSize: 11, color: muted }}>Próprio: <strong style={{ color: text }}>{formatBytes(guard.own_used_bytes)}</strong></div>
              <div style={{ fontSize: 11, color: muted }}>Livre no orçamento: <strong style={{ color: text }}>{formatBytes(guard.free_bytes)}</strong></div>
              <div style={{ fontSize: 11, color: muted }}>Reserva: <strong style={{ color: text }}>{formatBytes(guard.reserved_bytes)}</strong></div>
            </div>
            {guard.server_allocations.length > 0 && (
              <div style={{ fontSize: 11, color: muted, marginTop: 10, lineHeight: 1.55 }}>
                Alocação declarada por servidor (orçamento, não uso medido):{' '}
                {guard.server_allocations.map(([id, bytes]) => `${id}: ${formatBytes(bytes)}`).join(' • ')}
              </div>
            )}
          </>
        )}
      </div>

      <div style={head}>DISPOSITIVOS DA CONTA</div>
      <div style={card}>
        {self ? (
          <div style={{ fontSize: 11, color: muted, marginBottom: 10 }}>
            Este aparelho: <strong style={{ color: text }}>{self.name}</strong> ({shortDeviceId(self.device_id)}) •{' '}
            {deviceStateLabel(self)}
          </div>
        ) : (
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 10 }}>
            <input
              value={selfName}
              maxLength={40}
              onChange={(e) => setSelfName(e.target.value)}
              placeholder="nome deste aparelho"
              style={{ flex: '1 1 160px', minWidth: 0, background: inputBg, border: `1px solid ${borderColor}`, borderRadius: 8, padding: '9px 11px', color: text, fontSize: 13 }}
            />
            <button type="button" onClick={() => void registrarEste()} disabled={carregando} style={botao(true)}>
              Registrar este aparelho
            </button>
          </div>
        )}

        {ordenados.length === 0 ? (
          <div style={{ fontSize: 11, color: muted }}>Nenhum aparelho registrado ainda.</div>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            {ordenados.map((d) => (
              <div
                key={d.device_id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  border: `1px solid ${borderColor}`,
                  borderRadius: 8,
                  padding: '8px 10px',
                  opacity: d.revoked_at ? 0.65 : 1,
                }}
              >
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontSize: 12.5, fontWeight: 800, color: text, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {d.name} {self?.device_id === d.device_id ? '• este' : ''}
                  </div>
                  <div style={{ fontSize: 11, color: muted }}>
                    {shortDeviceId(d.device_id)} • {deviceStateLabel(d)}
                  </div>
                </div>
                {d.revoked_at ? (
                  <button type="button" onClick={() => void remover(d)} style={botao()}>Remover</button>
                ) : (
                  <button type="button" onClick={() => void revogar(d)} style={{ ...botao(), color: '#ff9c9c', borderColor: '#f23f4266' }}>
                    Revogar
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
        <div style={{ fontSize: 11, color: muted, marginTop: 10, lineHeight: 1.55 }}>
          Revogar remove a autorização do aparelho; ele não volta sozinho. A chave privada da conta
          nunca é enviada por este painel.
        </div>
      </div>

      {aviso && <div role="status" style={{ fontSize: 11, color: accent, marginTop: 4 }}>{aviso}</div>}
      {erro && <div role="alert" style={{ fontSize: 11, color: '#ff9c9c', marginTop: 4 }}>{erro}</div>}
    </div>
  )
}

export default StorageDeviceSettings
