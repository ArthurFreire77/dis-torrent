import { useEffect, useState } from 'react'
import type { OwnerTransferOffer } from '../../services/models'
import { Button, Modal, Notice, ui } from '../../shared/ui'

/** Convite recebido para virar dono. Aceitar é assinar a prova; recusar só descarta. */
export function OwnerTransferPrompt({
  offer,
  serverName,
  onAccept,
  onDecline,
}: {
  offer: OwnerTransferOffer | null
  serverName?: string
  onAccept: () => Promise<void>
  onDecline: () => Promise<void>
}) {
  const [ocupado, setOcupado] = useState<'aceitar' | 'recusar' | null>(null)
  const [erro, setErro] = useState<string | null>(null)

  useEffect(() => {
    setErro(null)
    setOcupado(null)
  }, [offer?.nonce])

  if (!offer) return null
  const quem = offer.nickname || offer.from_fp.slice(0, 12)
  const expira = new Date(offer.exp_ms).toLocaleTimeString('pt-BR', {
    hour: '2-digit',
    minute: '2-digit',
  })

  async function executar(acao: 'aceitar' | 'recusar') {
    setOcupado(acao)
    setErro(null)
    try {
      if (acao === 'aceitar') await onAccept()
      else await onDecline()
    } catch (e) {
      setErro(String((e as { message?: string })?.message ?? e))
    } finally {
      setOcupado(null)
    }
  }

  return (
    <Modal
      open
      onClose={() => { if (!ocupado) void executar('recusar') }}
      title="Receber a propriedade?"
      subtitle={serverName || offer.community_id}
      width={520}
      footer={
        <>
          <span style={{ flex: 1 }} />
          <Button
            onClick={() => void executar('recusar')}
            disabled={!!ocupado}
            busy={ocupado === 'recusar'}
          >
            Recusar
          </Button>
          <Button
            variant="primary"
            icon="crown"
            onClick={() => void executar('aceitar')}
            disabled={!!ocupado}
            busy={ocupado === 'aceitar'}
          >
            Aceitar e virar dono
          </Button>
        </>
      }
    >
      <Notice tone="warning" icon="warn">
        <strong>{quem}</strong> ofereceu a propriedade deste servidor. Se aceitar, você passa a ser
        o dono e {quem} vira membro. A oferta expira às {expira}.
      </Notice>
      <p style={{ margin: '12px 0 0', fontSize: 12, color: ui.muted }}>
        O aceite é assinado pela sua identidade e vale mesmo que o dono antigo esteja offline. Os
        outros membros só reconhecem a troca com a prova assinada pelos dois lados.
      </p>
      {erro && (
        <div style={{ marginTop: 12 }}>
          <Notice tone="danger" icon="warn">{erro}</Notice>
        </div>
      )}
    </Modal>
  )
}
