import { useMemo } from 'react'
import type { NetworkMapModel, NetworkMapNode } from '../services/networkMap'
import { themedPalette } from '../shared/theme'

const t = themedPalette({
  input: '#1e1f22', border: '#26272b', accent: '#5865f2', green: '#23a559',
  yellow: '#f0b232', red: '#f23f42', text: '#dbdee1', heading: '#f2f3f5', muted: '#949ba4',
})

const STATE_COLORS: Record<NetworkMapNode['state'], string> = {
  online: t.green,
  connecting: t.yellow,
  offline: '#80848e',
  unknown: t.muted,
}

const HEALTH_COLORS: Record<NetworkMapModel['health'], string> = {
  saudavel: t.green,
  atencao: t.yellow,
  degradada: t.red,
  desconhecida: t.muted,
}

const HEALTH_LABELS: Record<NetworkMapModel['health'], string> = {
  saudavel: 'saudável',
  atencao: 'atenção',
  degradada: 'degradada',
  desconhecida: 'desconhecida',
}

interface Pt { x: number; y: number }

/** Posições fixas por papel: você à esquerda, relays no meio, peers à direita. */
function layout(model: NetworkMapModel): Map<string, Pt> {
  const pos = new Map<string, Pt>()
  pos.set('self', { x: 90, y: 170 })
  const relays = model.nodes.filter((n) => n.kind === 'relay')
  const peers = model.nodes.filter((n) => n.kind === 'peer')
  relays.forEach((n, i) => {
    pos.set(n.id, { x: 330, y: relays.length === 1 ? 60 : 45 + (i * 110) / (relays.length - 1) })
  })
  peers.forEach((n, i) => {
    pos.set(n.id, { x: 600, y: peers.length === 1 ? 170 : 45 + (i * 260) / (peers.length - 1) })
  })
  return pos
}

export default function NetworkMap({ model }: { model: NetworkMapModel }) {
  const pos = useMemo(() => layout(model), [model])

  const natLabel = model.connectivity.nat.known ? (model.connectivity.nat.ok ? 'ok' : 'falhou') : 'desconhecido'
  const dhtLabel = model.connectivity.dht.known ? (model.connectivity.dht.ok ? 'ok' : 'falhou') : 'desconhecido'

  return (
    <div data-testid="network-map" style={{ background: t.input, border: `1px solid ${t.border}`, borderRadius: 10, padding: '12px 14px', marginBottom: 14 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 8, flexWrap: 'wrap' }}>
        <h4 style={{ margin: 0, fontSize: 13, fontWeight: 900, color: t.heading, flex: 1 }}>Mapa de Rede</h4>
        <span style={{ fontSize: 10, fontWeight: 800, letterSpacing: 0.5, color: t.heading, background: `${HEALTH_COLORS[model.health]}33`, border: `1px solid ${HEALTH_COLORS[model.health]}88`, borderRadius: 99, padding: '3px 10px' }}>
          saúde: {HEALTH_LABELS[model.health]}
        </span>
        {model.sync && (
          <span style={{ fontSize: 10, fontWeight: 800, letterSpacing: 0.5, color: t.muted }}>
            rede: {model.sync}
          </span>
        )}
      </div>
      <p style={{ margin: '0 0 8px', fontSize: 11, color: t.muted, lineHeight: 1.5 }}>
        Você fica à esquerda, os relays no meio e as conexões à direita. Linha verde é conexão
        direta; linha tracejada passa por relay. Os nomes são temporários e mudam a cada sessão.
      </p>
      <div role="status" style={{ position: 'absolute', width: 1, height: 1, overflow: 'hidden', clip: 'rect(0 0 0 0)' }}>
        {model.counts.peers} conexões, {model.counts.direct} diretas e {model.counts.relay} via relay.
        Saúde da rede: {HEALTH_LABELS[model.health]}.
      </div>

      <svg viewBox="0 0 720 340" width="100%" role="img" aria-label="Mapa visual da rede: você, relays e conexões" style={{ display: 'block', maxHeight: 340 }}>
        {model.edges.map((e) => {
          const a = pos.get(e.from)
          const b = pos.get(e.to)
          if (!a || !b) return null
          const stroke = e.kind === 'direct' ? t.green : t.accent
          return (
            <line
              key={e.id}
              x1={a.x} y1={a.y} x2={b.x} y2={b.y}
              stroke={stroke}
              strokeWidth={2}
              strokeDasharray={e.kind === 'relay' ? '6 4' : undefined}
              opacity={0.75}
            />
          )
        })}
        {model.nodes.map((n) => {
          const p = pos.get(n.id)
          if (!p) return null
          const r = n.kind === 'self' ? 18 : 12
          const fill = n.kind === 'self' ? t.accent : STATE_COLORS[n.state]
          return (
            <g key={n.id}>
              <circle cx={p.x} cy={p.y} r={r} fill={fill} stroke={t.border} strokeWidth={1.5} opacity={0.95} />
              <text x={p.x} y={p.y + r + 14} textAnchor="middle" fontSize={11} fontWeight={700} fill={t.text}>{n.label}</text>
            </g>
          )
        })}
      </svg>

      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginTop: 10, fontSize: 11, color: t.muted }}>
        <span>{model.counts.peers} peer(s)</span>
        <span style={{ color: t.green, fontWeight: 700 }}>{model.counts.direct} direta(s)</span>
        <span style={{ color: t.accent, fontWeight: 700 }}>{model.counts.relay} via relay</span>
        <span>{model.counts.relays} relay(s)</span>
        <span>· NAT: {natLabel}</span>
        <span>· DHT: {dhtLabel}</span>
        <span>
          · réplicas:{' '}
          {model.replicas.available
            ? `${model.replicas.scarce ?? '?'} conteúdo(s) com poucas cópias · ${model.replicas.records ?? '?'} registro(s)`
            : 'indisponível'}
        </span>
      </div>

      <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', marginTop: 8, fontSize: 10.5, color: t.muted }}>
        <span><span style={{ color: t.green }}>●</span> conexão online</span>
        <span><span style={{ color: t.yellow }}>●</span> conectando</span>
        <span><span style={{ color: '#80848e' }}>●</span> offline</span>
        <span><span style={{ color: t.green }}>—</span> rota direta</span>
        <span><span style={{ color: t.accent }}>--</span> rota via relay</span>
        <span style={{ fontStyle: 'italic' }}>sem IP, fingerprint, apelido ou identificador fixo</span>
      </div>
    </div>
  )
}
