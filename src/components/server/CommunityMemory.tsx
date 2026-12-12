// Community Memory (DI Parte 13): lista, busca, categorias, criação/edição
// explícita, links e histórico. Permissão é do backend: a UI só reflete.
import { useCallback, useEffect, useState } from 'react'
import { Button, EmptyState, helpStyle, IconButton, Modal, Notice, Select, TextArea, TextField, ui } from '../../shared/ui'
import {
  communityMemoryCategories,
  communityMemoryDelete,
  communityMemoryHistory,
  communityMemoryList,
  communityMemorySave,
  isMemoryPermissionError,
  memoryMatchesQuery,
  MEMORY_LIMITS,
  validateMemoryDraft,
  type MemoryDraft,
  type MemoryItemView,
  type MemoryPageView,
  type MemoryRevisionView,
} from '../../services/communityMemory'

const PAGE_LIMIT = 50

interface EditorState {
  itemId: string | null
  draft: MemoryDraft
}

const emptyDraft = (): MemoryDraft => ({
  title: '',
  body: '',
  category: '',
  links: [],
  isPublic: true,
})

/** Painel de memória da comunidade. Só cria/edita/exclui por ação explícita. */
export function CommunityMemory({ communityId }: { communityId: string }) {
  const [page, setPage] = useState<MemoryPageView | null>(null)
  const [q, setQ] = useState('')
  const [category, setCategory] = useState('')
  const [cats, setCats] = useState<[string, number][]>([])
  const [loading, setLoading] = useState(false)
  const [erro, setErro] = useState<string | null>(null)
  const [semPermissao, setSemPermissao] = useState(false)
  const [editor, setEditor] = useState<EditorState | null>(null)
  const [errosForm, setErrosForm] = useState<string[]>([])
  const [salvando, setSalvando] = useState(false)
  const [historico, setHistorico] = useState<{ item: MemoryItemView; revs: MemoryRevisionView[] } | null>(null)
  const [confirmar, setConfirmar] = useState<MemoryItemView | null>(null)

  const carregar = useCallback(
    async (busca: string, cat: string) => {
      setLoading(true)
      setErro(null)
      try {
        const p = await communityMemoryList(communityId, { q: busca, category: cat, limit: PAGE_LIMIT })
        setPage(p)
        setCats(await communityMemoryCategories(communityId))
        setSemPermissao(false)
      } catch (e) {
        const msg = String((e as { message?: string })?.message ?? e)
        setErro(msg)
        setSemPermissao(isMemoryPermissionError(msg))
      } finally {
        setLoading(false)
      }
    },
    [communityId],
  )

  useEffect(() => {
    void carregar('', '')
  }, [carregar])

  function buscar() {
    void carregar(q, category)
  }

  function abrirEditor(item: MemoryItemView | null) {
    setErrosForm([])
    if (item) {
      setEditor({
        itemId: item.id,
        draft: {
          title: item.title,
          body: item.body,
          category: item.category,
          links: [...item.links],
          isPublic: item.public,
        },
      })
    } else {
      setEditor({ itemId: null, draft: emptyDraft() })
    }
  }

  async function salvar() {
    if (!editor) return
    const erros = validateMemoryDraft(editor.draft, editor.itemId)
    setErrosForm(erros)
    if (erros.length) return
    setSalvando(true)
    setErro(null)
    try {
      await communityMemorySave(communityId, editor.draft, editor.itemId)
      setEditor(null)
      await carregar(q, category)
    } catch (e) {
      setErrosForm([String((e as { message?: string })?.message ?? e)])
    } finally {
      setSalvando(false)
    }
  }

  async function excluir(item: MemoryItemView) {
    setErro(null)
    try {
      await communityMemoryDelete(communityId, item.id)
      setConfirmar(null)
      await carregar(q, category)
    } catch (e) {
      setErro(String((e as { message?: string })?.message ?? e))
      setConfirmar(null)
    }
  }

  async function abrirHistorico(item: MemoryItemView) {
    setErro(null)
    try {
      const revs = await communityMemoryHistory(communityId, item.id)
      setHistorico({ item, revs })
    } catch (e) {
      setErro(String((e as { message?: string })?.message ?? e))
    }
  }

  const visiveis = (page?.items ?? []).filter((it) => memoryMatchesQuery(it, q, category))

  if (semPermissao) {
    return (
      <div style={{ padding: ui.lg }}>
        <Notice tone="warning" icon="lock">
          Sem permissão para ler a memória desta comunidade.
        </Notice>
      </div>
    )
  }

  return (
    <div style={{ padding: ui.lg, display: 'flex', flexDirection: 'column', gap: ui.md }}>
      <div style={{ display: 'flex', gap: ui.sm, alignItems: 'center', flexWrap: 'wrap' }}>
        <div style={{ flex: 1, minWidth: 180 }}>
          <TextField
            value={q}
            onChange={setQ}
            placeholder="Buscar por título, corpo ou categoria"
          />
        </div>
        <div style={{ width: 180 }}>
          <Select
            value={category}
            onChange={setCategory}
            options={[
              { value: '', label: 'Todas as categorias' },
              ...cats.map(([c, n]) => ({ value: c, label: `${c} (${n})` })),
            ]}
          />
        </div>
        <Button onClick={buscar} disabled={loading} busy={loading}>
          Buscar
        </Button>
        <Button variant="primary" icon="plus" onClick={() => abrirEditor(null)}>
          Novo item
        </Button>
      </div>

      {erro && (
        <Notice tone="danger" icon="warn">
          {erro}
        </Notice>
      )}

      {loading && !page ? (
        <div style={{ ...helpStyle, padding: ui.lg }}>Carregando memória…</div>
      ) : visiveis.length === 0 ? (
        <EmptyState
          icon="file"
          title="Nada salvo ainda"
          hint="Itens aqui só existem quando alguém os cria explicitamente. Use “Novo item” para guardar decisões, regras, tutoriais e referências."
          action={
            <Button variant="primary" onClick={() => abrirEditor(null)}>
              Criar o primeiro item
            </Button>
          }
        />
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: ui.sm }}>
          {visiveis.map((it) => (
            <div
              key={it.id}
              style={{
                background: ui.surface,
                border: `1px solid ${ui.border}`,
                borderRadius: ui.radius,
                padding: ui.md,
                display: 'flex',
                flexDirection: 'column',
                gap: ui.xs,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: ui.sm }}>
                <strong style={{ color: ui.heading, flex: 1, minWidth: 0 }}>{it.title}</strong>
                {!it.public && (
                  <span style={{ fontSize: 11, color: ui.muted }} title="Visível a dono, moderação e autor">
                    privada
                  </span>
                )}
                <span style={{ fontSize: 11, color: ui.muted }}>v{it.version}</span>
                <IconButton icon="history" label="Histórico" onClick={() => void abrirHistorico(it)} />
                <IconButton
                  icon="edit"
                  label="Editar"
                  onClick={() => abrirEditor(it)}
                />
                <IconButton icon="trash" label="Excluir" onClick={() => setConfirmar(it)} />
              </div>
              {it.category && (
                <span style={{ fontSize: 11, color: ui.muted }}>Categoria: {it.category}</span>
              )}
              {it.body && (
                <div style={{ fontSize: 13, color: ui.text, whiteSpace: 'pre-wrap' }}>{it.body}</div>
              )}
              {it.links.length > 0 && (
                <div style={{ fontSize: 12, color: ui.muted }}>
                  Liga:{' '}
                  {it.links
                    .map((l) => page?.items.find((o) => o.id === l)?.title ?? l)
                    .join(', ')}
                </div>
              )}
              <span style={{ fontSize: 11, color: ui.muted }}>
                por {it.author_fp.slice(0, 12)} · {new Date(it.updated_at).toLocaleString('pt-BR')}
              </span>
            </div>
          ))}
          {page && page.next_cursor_ts !== null && (
            <Button
              onClick={() =>
                void carregar(q, category).then(() => undefined)
              }
            >
              Há {page.total - page.items.length} itens fora desta página (refine a busca)
            </Button>
          )}
        </div>
      )}

      {editor && (
        <Modal
          open
          onClose={() => { if (!salvando) setEditor(null) }}
          title={editor.itemId ? 'Editar item da memória' : 'Novo item da memória'}
          subtitle="Criação explícita: nada é gerado a partir de mensagens."
          width={560}
          footer={
            <>
              <span style={{ flex: 1 }} />
              <Button onClick={() => setEditor(null)} disabled={salvando}>
                Cancelar
              </Button>
              <Button variant="primary" onClick={() => void salvar()} disabled={salvando} busy={salvando}>
                {editor.itemId ? 'Salvar alterações' : 'Criar item'}
              </Button>
            </>
          }
        >
          <div style={{ display: 'flex', flexDirection: 'column', gap: ui.md }}>
            {errosForm.length > 0 && (
              <Notice tone="danger" icon="warn">
                {errosForm.join(' · ')}
              </Notice>
            )}
            <TextField
              value={editor.draft.title}
              onChange={(v) => setEditor({ ...editor, draft: { ...editor.draft, title: v } })}
              placeholder={`Título (até ${MEMORY_LIMITS.maxTitle} caracteres)`}
            />
            <TextField
              value={editor.draft.category}
              onChange={(v) => setEditor({ ...editor, draft: { ...editor.draft, category: v } })}
              placeholder={`Categoria (até ${MEMORY_LIMITS.maxCategory} caracteres)`}
            />
            <TextArea
              value={editor.draft.body}
              onChange={(v) => setEditor({ ...editor, draft: { ...editor.draft, body: v } })}
              placeholder={`Conteúdo (até ${MEMORY_LIMITS.maxBody} caracteres)`}
              rows={8}
            />
            <label style={{ display: 'flex', gap: ui.sm, alignItems: 'center', fontSize: 13 }}>
              <input
                type="checkbox"
                checked={editor.draft.isPublic}
                onChange={(e) => setEditor({ ...editor, draft: { ...editor.draft, isPublic: e.target.checked } })}
              />
              Público para todos os membros (desmarque para restringir a dono/moderação/autor)
            </label>
            <div>
              <div style={{ ...helpStyle, marginBottom: ui.xs }}>
                Ligações com outros itens ({editor.draft.links.length}/{MEMORY_LIMITS.maxLinks})
              </div>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: ui.xs }}>
                {(page?.items ?? [])
                  .filter((o) => o.id !== editor.itemId)
                  .map((o) => {
                    const on = editor.draft.links.includes(o.id)
                    return (
                      <button
                        key={o.id}
                        type="button"
                        onClick={() =>
                          setEditor({
                            ...editor,
                            draft: {
                              ...editor.draft,
                              links: on
                                ? editor.draft.links.filter((l) => l !== o.id)
                                : [...editor.draft.links, o.id],
                            },
                          })
                        }
                        style={{
                          fontSize: 12,
                          padding: '2px 8px',
                          borderRadius: 999,
                          cursor: 'pointer',
                          border: `1px solid ${on ? ui.accent : ui.borderStrong}`,
                          color: on ? ui.accent : ui.muted,
                          background: 'transparent',
                        }}
                      >
                        {o.title}
                      </button>
                    )
                  })}
              </div>
            </div>
          </div>
        </Modal>
      )}

      {historico && (
        <Modal
          open
          onClose={() => setHistorico(null)}
          title={`Histórico: ${historico.item.title}`}
          subtitle={`${historico.revs.length} alteração(ões) registrada(s)`}
          width={560}
          footer={
            <>
              <span style={{ flex: 1 }} />
              <Button onClick={() => setHistorico(null)}>Fechar</Button>
            </>
          }
        >
          {historico.revs.length === 0 ? (
            <div style={{ ...helpStyle }}>Este item nunca foi editado.</div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: ui.md }}>
              {historico.revs.map((r) => (
                <div
                  key={`${r.version}-${r.edited_at}`}
                  style={{
                    border: `1px solid ${ui.border}`,
                    borderRadius: ui.radius,
                    padding: ui.sm,
                    fontSize: 13,
                  }}
                >
                  <div style={{ color: ui.muted, fontSize: 11, marginBottom: 4 }}>
                    v{r.version} · por {r.edited_by.slice(0, 12)} ·{' '}
                    {new Date(r.edited_at).toLocaleString('pt-BR')}
                  </div>
                  <strong style={{ color: ui.heading }}>{r.title}</strong>
                  <div style={{ whiteSpace: 'pre-wrap', marginTop: 4 }}>{r.body}</div>
                </div>
              ))}
            </div>
          )}
        </Modal>
      )}

      {confirmar && (
        <Modal
          open
          onClose={() => setConfirmar(null)}
          title="Excluir item da memória?"
          subtitle={confirmar.title}
          width={440}
          footer={
            <>
              <span style={{ flex: 1 }} />
              <Button onClick={() => setConfirmar(null)}>Cancelar</Button>
              <Button variant="primary" icon="trash" onClick={() => void excluir(confirmar)}>
                Excluir
              </Button>
            </>
          }
        >
          <Notice tone="warning" icon="warn">
            O item sai da memória e as ligações que apontam para ele são limpas. A ação é local nesta
            versão (sem sincronização distribuída).
          </Notice>
        </Modal>
      )}
    </div>
  )
}
