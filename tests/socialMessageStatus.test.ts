import assert from 'node:assert/strict'
import { describe, test } from 'node:test'
import {
  applyStatusToMessage,
  applyStatusToMessages,
  mergeMessageStatus,
  recordStatus,
  type StatusOverlay,
} from '../src/services/messageStatusReconcile.ts'

type Msg = { id: string; status: 'pending' | 'sending' | 'sent' | 'delivered' | 'failed' | 'ok' | 'read' }

const msg = (id: string, status: Msg['status']): Msg => ({ id, status })

/** Simula o caminho do hook: evento chega, depois a mensagem entra na lista. */
function reconcileAppend(list: Msg[], overlay: StatusOverlay, incoming: Msg): Msg[] {
  const next = applyStatusToMessage(incoming, overlay)
  if (list.some((m) => m.id === incoming.id)) return list
  return [...list, next]
}

describe('reconciliação de status por ID', () => {
  test('status entregue ANTES do replace otimista não se perde (relógio vira check)', () => {
    const overlay: StatusOverlay = new Map()
    recordStatus(overlay, 'm-1', 'delivered')
    const definitiva = msg('m-1', 'pending')
    const out = applyStatusToMessage(definitiva, overlay)
    assert.equal(out.status, 'delivered')
  })

  test('status depois do replace atualiza normalmente', () => {
    const overlay: StatusOverlay = new Map()
    let lista = [msg('m-1', 'pending')]
    recordStatus(overlay, 'm-1', 'sent')
    lista = lista.map((m) => applyStatusToMessage(m, overlay))
    assert.equal(lista[0].status, 'sent')
    recordStatus(overlay, 'm-1', 'delivered')
    lista = lista.map((m) => applyStatusToMessage(m, overlay))
    assert.equal(lista[0].status, 'delivered')
  })

  test('evento antigo (sent) não rebaixa um status terminal (delivered/read)', () => {
    assert.equal(mergeMessageStatus('delivered', 'sent'), 'delivered')
    assert.equal(mergeMessageStatus('read', 'delivered'), 'read')
    assert.equal(mergeMessageStatus('delivered', 'read'), 'read')
  })

  test('falha explícita reenviada volta para sending; falha após envio é aceita', () => {
    assert.equal(mergeMessageStatus('failed', 'sending'), 'sending')
    assert.equal(mergeMessageStatus('sent', 'failed'), 'failed')
  })

  test('duas figurinhas seguidas reconciliam status independentes', () => {
    const overlay: StatusOverlay = new Map()
    recordStatus(overlay, 'segunda', 'delivered')
    let lista = [msg('primeira', 'sent')]
    // A segunda entra depois, com o snapshot antigo do comando.
    lista = reconcileAppend(lista, overlay, msg('segunda', 'pending'))
    let porId = new Map(lista.map((m) => [m.id, m.status]))
    assert.equal(porId.get('primeira'), 'sent')
    assert.equal(porId.get('segunda'), 'delivered', 'a segunda não herda o status da primeira')

    recordStatus(overlay, 'primeira', 'delivered')
    lista = applyStatusToMessages(lista, overlay)
    porId = new Map(lista.map((m) => [m.id, m.status]))
    assert.equal(porId.get('primeira'), 'delivered')
    assert.equal(porId.get('segunda'), 'delivered')
  })

  test('overlay tem teto e descarta a entrada mais antiga', () => {
    const overlay: StatusOverlay = new Map()
    recordStatus(overlay, 'a', 'sent', 2)
    recordStatus(overlay, 'b', 'sent', 2)
    recordStatus(overlay, 'c', 'sent', 2)
    assert.equal(overlay.size, 2)
    assert.equal(overlay.has('a'), false)
    assert.equal(overlay.has('c'), true)
  })
})
