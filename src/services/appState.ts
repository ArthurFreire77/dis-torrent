import { services } from './index'
import type { NetworkState, PresenceStatus } from './models'
import { getPrefs, setPrefs, subscribePrefs, notificationPolicyJson } from '../shared/prefs'
import { derivePresence } from './notificationRules'
import { computeAppActivity, shouldAnnouncePresence, type AppActivity } from './presenceSync.ts'
import { isTauriRuntime, isAndroidRuntime } from '../shared/runtime.ts'
import { createEmitter } from '../shared/emitter.ts'

export { derivePresence }
export type { AppActivity }

export interface AppStateSnapshot {
  connection: NetworkState
  onlinePeers: number
  activity: AppActivity
  desiredPresence: PresenceStatus
  presence: PresenceStatus
  backgroundSupported: boolean
}

type Listener = (s: AppStateSnapshot) => void

const snapshotEmitter = createEmitter<AppStateSnapshot>()

let connection: NetworkState = 'DISCONNECTED'
let onlinePeers = 0
let activity: AppActivity = 'active'
let desiredPresence: PresenceStatus = 'online'
let presence: PresenceStatus = 'online'
let backgroundSupported = false
let started = false
let unsubEngine: (() => void) | null = null
let pollTimer: ReturnType<typeof setInterval> | null = null
let lastAnnounced: PresenceStatus | null = null
let lastAnnouncedAt = 0
let lastTrayLabel = ''
let lastTrayUnread = -1
let prefsUnsub: (() => void) | null = null
let deviceId: string | null = null
let devicePromise: Promise<string | null> | null = null
let presenceTimer: ReturnType<typeof setInterval> | null = null
let myFingerprint = ''

function makeSessionId(): string {
  try {
    const id = crypto.randomUUID().replace(/[^A-Za-z0-9_-]/g, '')
    if (id) return id.slice(0, 64)
  } catch {  }
  return `s-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`
}

const deviceSessionId = makeSessionId()

async function ensureDeviceId(): Promise<string | null> {
  if (deviceId) return deviceId
  if (!services.deviceSelfEnsure) return null
  // Duas chamadas no boot não podem registrar duas chaves de instalação.
  if (!devicePromise) {
    devicePromise = services.deviceSelfEnsure('este aparelho')
      .then((device) => {
        deviceId = device.device_id
        return deviceId
      })
      .catch(() => null)
      .finally(() => { devicePromise = null })
  }
  return devicePromise
}

/// Publica a sessão deste aparelho. O core replica o evento para os outros
/// aparelhos da conta e expira a sessão sozinho quando o heartbeat para.
function publishDevicePresence(status: PresenceStatus) {
  const update = services.deviceSelfPresenceUpdate
  if (!update) return
  const deviceStatus: PresenceStatus = status === 'invisible' ? 'offline' : status
  void (async () => {
    const id = await ensureDeviceId()
    if (!id) return
    try { await update(id, deviceSessionId, deviceStatus) } catch {  }
  })()
}

export function appStateSnapshot(): AppStateSnapshot {
  return { connection, onlinePeers, activity, desiredPresence, presence, backgroundSupported }
}

export function subscribeAppState(cb: Listener): () => void {
  return snapshotEmitter.subscribe(cb)
}

function emit() {
  snapshotEmitter.emit(appStateSnapshot())
}

function isTauri(): boolean {
  return isTauriRuntime()
}

function isAndroid(): boolean {
  return isAndroidRuntime()
}

function syncPresence(force = false) {
  const keep = getPrefs().presenceInBackground === 'online'
  const next = derivePresence(desiredPresence, activity, keep)
  const changed = presence !== next
  presence = next
  if (changed) emit()
  const now = Date.now()
  const announce = shouldAnnouncePresence({
    previous: { status: lastAnnounced, atMs: lastAnnouncedAt },
    next,
    nowMs: now,
    force,
  })
  if (!announce) return
  lastAnnounced = next
  lastAnnouncedAt = now
  void services.presenceSet(next, '', '').catch(() => {})
  publishDevicePresence(next)
}

export function setDesiredPresence(status: PresenceStatus) {
  desiredPresence = status
  setPrefs({ myPresence: status })
  syncPresence()
}

export function desiredPresenceNow(): PresenceStatus {
  return desiredPresence
}

export function setActivity(next: AppActivity) {
  if (activity === next) return
  activity = next
  syncPresence()
}

function computeActivity(): AppActivity {
  try {
    if (typeof document === 'undefined') return 'active'
    return computeAppActivity({
      hidden: document.visibilityState === 'hidden',
      hasFocus: document.hasFocus(),
      mobile: isAndroid(),
    })
  } catch { return 'active' }
}

function syncConnection(next: NetworkState, peers: number) {
  const cameOnline = connection !== next && next === 'CONNECTED'
  const changed = connection !== next || onlinePeers !== peers
  connection = next
  onlinePeers = peers
  if (changed) emit()
  pushTray()
  // Link novo/recuperado: o peer pode ter expirado nosso status enquanto estávamos fora.
  if (cameOnline) syncPresence(true)
}

function pushTray() {
  if (!backgroundSupported) return
  if (connection === lastTrayLabel && lastTrayUnread === trayUnread) return
  lastTrayLabel = connection
  lastTrayUnread = trayUnread
  void services.backgroundSetConnection(connection, onlinePeers, trayUnread).catch(() => {})
}

let trayUnread = 0
export function setTrayUnread(n: number) {
  trayUnread = Math.max(0, n)
  pushTray()
}

let netTimer: ReturnType<typeof setInterval> | null = null

async function refreshNetwork() {
  try {
    const st = await services.networkStatus()
    syncConnection(st.state, st.online_peers)
  } catch {  }
}

export function initAppState() {
  if (started) return
  started = true
  desiredPresence = getPrefs().myPresence ?? 'online'
  activity = computeActivity()
  presence = derivePresence(desiredPresence, activity, getPrefs().presenceInBackground === 'online')

  if (typeof window !== 'undefined') {
    const onActivity = () => {
      const next = computeActivity()
      const wasBackground = activity === 'background'
      setActivity(next)
      // Retomada com o mesmo status não era reenviada; o contato ficava offline.
      if (next === 'active' && wasBackground) syncPresence(true)
    }
    const onOnline = () => {
      void refreshNetwork()
      syncPresence(true)
    }
    window.addEventListener('focus', onActivity)
    window.addEventListener('blur', onActivity)
    window.addEventListener('pageshow', onActivity)
    window.addEventListener('online', onOnline)
    document.addEventListener('visibilitychange', onActivity)
    window.addEventListener('beforeunload', () => setActivity('background'))
    if (isTauri()) {
      void import('@tauri-apps/api/event')
        .then(({ listen }) => listen<{ active: boolean }>('distorrent://activity', (e) => {
          if (e.payload?.active) {
            setActivity('active')
            syncPresence(true)
          } else {
            setActivity('background')
          }
        }))
        .catch(() => {  })
    }
  }

  unsubEngine = services.subscribe((ev) => {
    if (ev.type === 'state_changed') syncConnection(ev.state, ev.online_peers)
    else if (ev.type === 'presence_changed' && myFingerprint && ev.fp === myFingerprint) {
      publishDevicePresence(ev.status as PresenceStatus)
    }
  })
  void services.identityGet()
    .then((id) => { myFingerprint = id?.fingerprint ?? '' })
    .catch(() => {  })
  void refreshNetwork()
  netTimer = setInterval(() => { void refreshNetwork() }, 20000)
  presenceTimer = setInterval(() => {
    // Heartbeat: reafirma status e sessão do aparelho mesmo sem mudança local.
    syncPresence()
    publishDevicePresence(presence)
  }, 30000)

  if (services.kind === 'native' && !isAndroid()) {    void services.backgroundPrefs()
      .then((p) => {
        backgroundSupported = p.tray
        const cur = getPrefs()
        if (cur.startMinimized !== p.start_minimized || cur.closeToTray !== p.close_to_tray) {
          setPrefs({ startMinimized: p.start_minimized, closeToTray: p.close_to_tray })
        }
        emit()
        pushTray()
      })
      .catch(() => { backgroundSupported = false })
    void services.autostartEnsure()
      .then((on) => {
        const cur = getPrefs()
        if (cur.autostart !== on) setPrefs({ autostart: on })
      })
      .catch(() => {  })
  }

  if (services.kind === 'native') {
    const p = getPrefs()
    void services
      .notifyPrefsSet(p.notifySystem, p.notifyPreview, notificationPolicyJson())
      .catch(() => {})
    const offPrefs = subscribePrefs(() => {
      const cur = getPrefs()
      void services
        .notifyPrefsSet(cur.notifySystem, cur.notifyPreview, notificationPolicyJson())
        .catch(() => {})
    })
    prefsUnsub = () => { try { offPrefs() } catch {  } }

    if (isAndroid()) {
      void services.backgroundServiceSet(p.notifySystem).catch(() => {})
    }
  }

  syncPresence()
}

export function shutdownAppState() {
  unsubEngine?.()
  unsubEngine = null
  prefsUnsub?.()
  prefsUnsub = null
  if (netTimer) { clearInterval(netTimer); netTimer = null }
  if (presenceTimer) { clearInterval(presenceTimer); presenceTimer = null }
  deviceId = null
  myFingerprint = ''
  if (pollTimer) { clearInterval(pollTimer); pollTimer = null }
  snapshotEmitter.clear()
  started = false
}

export async function quitApplication(): Promise<void> {
  await services.appQuit()
}
