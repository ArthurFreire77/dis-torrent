// Apps P2P (Parte 16): instalação verificada, permissões e remoção.
// O host não executa código de app; o pacote fica guardado com hash conferido.
import { useCallback, useEffect, useRef, useState } from 'react'
import { services } from '../../services'
import type { AppManifestView, AppPermissionView, InstalledAppView } from '../../services/models'
import {
  appBudgetSummary,
  appVersionLabel,
  permissionLabel,
  publisherShort,
} from '../../services/appsView'
import { bytesToBase64 } from '../../shared/base64'

function messageOf(e: unknown): string {
  return String((e as { message?: string })?.message ?? e)
}

type Preview = {
  manifest: AppManifestView
  file: File
  grants: string[]
  trust: boolean
}

export function AppsSettings({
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
  const [apps, setApps] = useState<InstalledAppView[]>([])
  const [catalog, setCatalog] = useState<AppPermissionView[]>([])
  const [preview, setPreview] = useState<Preview | null>(null)
  const [busy, setBusy] = useState(false)
  const [carregando, setCarregando] = useState(true)
  const [erro, setErro] = useState<string | null>(null)
  const [aviso, setAviso] = useState<string | null>(null)
  const [confirmar, setConfirmar] = useState<string | null>(null)
  const fileRef = useRef<HTMLInputElement | null>(null)

  const disponivel =
    typeof services.appsList === 'function' &&
    typeof services.appsPackageVerifyBytes === 'function' &&
    typeof services.appsInstallPackageBytes === 'function'

  const recarregar = useCallback(async () => {
    if (!disponivel || !services.appsList) {
      setCarregando(false)
      return
    }
    try {
      const [lista, cat] = await Promise.all([
        services.appsList().catch(() => [] as InstalledAppView[]),
        services.appsPermissionCatalog?.().catch(() => [] as AppPermissionView[]) ??
          Promise.resolve([] as AppPermissionView[]),
      ])
      setApps(lista)
      setCatalog(cat)
    } catch (e) {
      setErro(messageOf(e))
    } finally {
      setCarregando(false)
    }
  }, [disponivel])

  useEffect(() => {
    void recarregar()
  }, [recarregar])

  const escolher = async (file: File) => {
    if (!services.appsPackageVerifyBytes) return
    setErro(null)
    setAviso(null)
    setPreview(null)
    setBusy(true)
    try {
      if (!/\.zip$/i.test(file.name)) throw new Error('escolha um pacote .zip do app')
      const bytes = new Uint8Array(await file.arrayBuffer())
      const manifest = await services.appsPackageVerifyBytes(file.name, bytesToBase64(bytes))
      const jaConfiado = apps.some((a) => a.publisher_fp === manifest.publisher_fp)
      setPreview({ manifest, file, grants: [], trust: jaConfiado })
      setAviso(
        'Assinatura e hashes conferidos. Nada foi instalado ainda; marque as permissões que você concede.',
      )
    } catch (e) {
      setErro(messageOf(e))
    } finally {
      setBusy(false)
      if (fileRef.current) fileRef.current.value = ''
    }
  }

  const instalar = async () => {
    if (!preview || !services.appsInstallPackageBytes) return
    setErro(null)
    setAviso(null)
    setBusy(true)
    try {
      if (preview.trust && services.appsTrustPublisher) {
        await services.appsTrustPublisher(preview.manifest.publisher_fp)
      }
      const bytes = new Uint8Array(await preview.file.arrayBuffer())
      const instalado = await services.appsInstallPackageBytes(
        preview.file.name,
        bytesToBase64(bytes),
        preview.grants,
      )
      setPreview(null)
      setAviso(`${appVersionLabel(instalado)} instalado com ${instalado.granted.length} permissão(ões).`)
      await recarregar()
    } catch (e) {
      setErro(messageOf(e))
    } finally {
      setBusy(false)
    }
  }

  const alternarGrant = async (app: InstalledAppView, perm: string) => {
    const concedida = app.granted.includes(perm)
    setErro(null)
    setAviso(null)
    try {
      if (concedida) await services.appsRevoke?.(app.id, perm)
      else await services.appsGrant?.(app.id, perm)
      setApps((atual) =>
        atual.map((a) =>
          a.id !== app.id
            ? a
            : {
                ...a,
                granted: concedida
                  ? a.granted.filter((p) => p !== perm)
                  : [...a.granted, perm],
              },
        ),
      )
      setAviso(
        concedida
          ? `Permissão ${perm} revogada para ${app.name}.`
          : `Permissão ${perm} concedida a ${app.name}.`,
      )
    } catch (e) {
      setErro(messageOf(e))
    }
  }

  const remover = async (app: InstalledAppView) => {
    setErro(null)
    setAviso(null)
    setBusy(true)
    try {
      await services.appsUninstall?.(app.id)
      setConfirmar(null)
      setAviso(`${app.name} removido.`)
      await recarregar()
    } catch (e) {
      setErro(messageOf(e))
    } finally {
      setBusy(false)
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
  const botao: React.CSSProperties = {
    background: accent,
    border: `1px solid ${accent}`,
    color: '#fff',
    borderRadius: 8,
    padding: '8px 12px',
    fontSize: 12,
    fontWeight: 800,
    cursor: busy ? 'default' : 'pointer',
    opacity: busy ? 0.6 : 1,
  }
  const botaoSecundario: React.CSSProperties = {
    background: 'transparent',
    border: `1px solid ${borderColor}`,
    color: text,
    borderRadius: 8,
    padding: '8px 12px',
    fontSize: 12,
    fontWeight: 700,
    cursor: 'pointer',
  }

  if (!disponivel) {
    return (
      <div data-testid="apps-settings">
        <div style={head}>APLICATIVOS P2P</div>
        <div style={card}>
          <div style={{ fontSize: 12, color: muted, lineHeight: 1.6 }}>
            Instalação de apps só existe no app nativo. Nesta versão web nada é
            verificado nem instalado.
          </div>
        </div>
      </div>
    )
  }

  return (
    <div data-testid="apps-settings">
      <div style={head}>APLICATIVOS P2P</div>
      <div style={card}>
        <div style={{ fontSize: 12, color: muted, lineHeight: 1.6, marginBottom: 10 }}>
          Um app é um <strong style={{ color: text }}>contrato de capacidades</strong>: o
          manifesto é assinado, cada arquivo tem hash conferido e as permissões nascem
          negadas. O pacote recebido por P2P fica guardado; esta versão ainda não executa
          código de app.
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          <input
            ref={fileRef}
            type="file"
            accept=".zip,application/zip"
            aria-label="Pacote do app (.zip)"
            onChange={(e) => {
              const file = e.target.files?.[0]
              if (file) void escolher(file)
            }}
            style={{ display: 'none' }}
          />
          <button
            type="button"
            style={botao}
            disabled={busy}
            onClick={() => fileRef.current?.click()}
          >
            Escolher pacote .zip
          </button>
          <span style={{ fontSize: 11, color: muted }}>
            {carregando ? 'carregando…' : `${apps.length} app(s) instalado(s)`}
          </span>
        </div>
      </div>

      {preview && (
        <div style={card} data-testid="apps-preview">
          <div style={{ display: 'flex', gap: 8, alignItems: 'baseline', flexWrap: 'wrap' }}>
            <span style={{ fontSize: 14, fontWeight: 800, color: text }}>
              {preview.manifest.name}
            </span>
            <span style={{ fontSize: 11, color: muted }}>{preview.manifest.version}</span>
            <span style={{ fontSize: 11, color: muted }}>
              publisher {publisherShort(preview.manifest.publisher_fp)}
            </span>
          </div>
          <div style={{ fontSize: 11, color: muted, marginTop: 4 }}>
            {preview.manifest.files && Object.keys(preview.manifest.files).length} arquivo(s)
            verificado(s) · entrada {preview.manifest.entry}
          </div>
          <div style={{ fontSize: 11, color: muted, marginTop: 4 }}>
            {appBudgetSummary(preview.manifest.limits)}
          </div>

          <label
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 10,
              marginTop: 10,
              fontSize: 12,
              color: text,
            }}
          >
            <input
              type="checkbox"
              checked={preview.trust}
              onChange={(e) =>
                setPreview((p) => (p ? { ...p, trust: e.target.checked } : p))
              }
              style={{ accentColor: accent, width: 16, height: 16 }}
            />
            Confio neste publisher e aceito novas versões assinadas por ele
          </label>

          <div style={{ marginTop: 10, display: 'flex', flexDirection: 'column', gap: 6 }}>
            {preview.manifest.permissions.length === 0 && (
              <div style={{ fontSize: 11, color: muted }}>
                Este app não declarou nenhuma permissão.
              </div>
            )}
            {preview.manifest.permissions.map((perm) => (
              <label
                key={perm}
                style={{
                  display: 'flex',
                  alignItems: 'flex-start',
                  gap: 10,
                  border: `1px solid ${borderColor}`,
                  borderRadius: 8,
                  padding: '8px 10px',
                  cursor: 'pointer',
                }}
              >
                <input
                  type="checkbox"
                  checked={preview.grants.includes(perm)}
                  onChange={(e) =>
                    setPreview((p) => {
                      if (!p) return p
                      const grants = e.target.checked
                        ? [...p.grants, perm]
                        : p.grants.filter((x) => x !== perm)
                      return { ...p, grants }
                    })
                  }
                  style={{ accentColor: accent, width: 16, height: 16, marginTop: 2 }}
                />
                <span style={{ fontSize: 11.5, color: text, lineHeight: 1.5 }}>
                  {permissionLabel(perm, catalog)}
                </span>
              </label>
            ))}
          </div>

          <div style={{ display: 'flex', gap: 8, marginTop: 12, flexWrap: 'wrap' }}>
            <button
              type="button"
              style={botao}
              disabled={busy || !preview.trust}
              title={preview.trust ? '' : 'Marque a confiança no publisher para instalar'}
              onClick={() => void instalar()}
            >
              Instalar com {preview.grants.length} permissão(ões)
            </button>
            <button
              type="button"
              style={botaoSecundario}
              disabled={busy}
              onClick={() => setPreview(null)}
            >
              Cancelar
            </button>
          </div>
        </div>
      )}

      {apps.map((app) => (
        <div key={app.id} style={card} data-testid={`apps-installed-${app.id}`}>
          <div style={{ display: 'flex', gap: 8, alignItems: 'baseline', flexWrap: 'wrap' }}>
            <span style={{ fontSize: 14, fontWeight: 800, color: text }}>
              {appVersionLabel(app)}
            </span>
            <span style={{ fontSize: 11, color: muted }}>
              publisher {publisherShort(app.publisher_fp)}
            </span>
          </div>
          <div style={{ fontSize: 11, color: muted, marginTop: 4 }}>
            {appBudgetSummary(app.limits)}
          </div>
          <div style={{ marginTop: 8, display: 'flex', flexDirection: 'column', gap: 5 }}>
            {app.declared.length === 0 && (
              <div style={{ fontSize: 11, color: muted }}>Nenhuma permissão declarada.</div>
            )}
            {app.declared.map((perm) => (
              <label
                key={perm}
                style={{ display: 'flex', alignItems: 'flex-start', gap: 10, cursor: 'pointer' }}
              >
                <input
                  type="checkbox"
                  checked={app.granted.includes(perm)}
                  onChange={() => void alternarGrant(app, perm)}
                  style={{ accentColor: accent, width: 16, height: 16, marginTop: 2 }}
                />
                <span style={{ fontSize: 11.5, color: text, lineHeight: 1.5 }}>
                  {permissionLabel(perm, catalog)}
                </span>
              </label>
            ))}
          </div>
          <div style={{ display: 'flex', gap: 8, marginTop: 10, flexWrap: 'wrap' }}>
            {confirmar === app.id ? (
              <>
                <button
                  type="button"
                  style={{ ...botaoSecundario, borderColor: '#ff6b6b', color: '#ff9c9c' }}
                  disabled={busy}
                  onClick={() => void remover(app)}
                >
                  Confirmar remoção
                </button>
                <button
                  type="button"
                  style={botaoSecundario}
                  disabled={busy}
                  onClick={() => setConfirmar(null)}
                >
                  Manter
                </button>
              </>
            ) : (
              <button
                type="button"
                style={botaoSecundario}
                disabled={busy}
                onClick={() => setConfirmar(app.id)}
              >
                Remover
              </button>
            )}
          </div>
        </div>
      ))}

      {(aviso || erro) && (
        <div
          role={erro ? 'alert' : 'status'}
          style={{ fontSize: 11, color: erro ? '#ff9c9c' : accent, marginTop: 4 }}
        >
          {erro ?? aviso}
        </div>
      )}
    </div>
  )
}

export default AppsSettings
