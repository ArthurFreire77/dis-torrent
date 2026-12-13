import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { isAndroidRuntime } from '../shared/runtime.ts'
import type {
  RelayLegStatus,
  AuditEntry,
  BotView,
  ChannelMeta,
  Conversation,
  ConversationOverview,
  EngineEvent,
  DisTorrentServices,
  FriendView,
  FriendOutcome,
  Identity,
  ModerationAction,
  NameCheckView,
  NameKind,
  NetworkStatusView,
  PeerView,
  PrivacyMode,
  PrivacySettings,
  RelayModeInfo,
  ReputationView,
  RoleView,
  ServerRules,
  StoredMessage,
  VoiceMediaStats,
  ReactionSummary,
  MsgMetaView,
  PresenceView,
  PresenceVisibility,
  AggregatedPresenceView,
  ProfileView,
  ThreadView,
  BanView,
  PollView,
  EventView,
  EmojiView,
  ReadCursor,
  SearchHit,
  BotLogView,
  WarnView,
  BotBridgeInfo,
  BotBridgeStatus,
  BotFolderInfo,
  BotPluginStatus,
} from './models'

export const tauriServices: DisTorrentServices = {
  kind: 'native',

  version: () => invoke<string>('get_app_version'),

  identityGet: () => invoke<Identity | null>('identity_get'),

  identityCreate: (nickname, password) =>
    invoke<Identity>('identity_create', { nickname, password: password ?? null }),

  vaultStatus: () => invoke<{ has_identity: boolean; has_vault: boolean; locked?: boolean }>('vault_status'),

  vaultUnlock: (password) => invoke<Identity>('vault_unlock', { password }),

  localAddresses: (port) => invoke<import('./models').LocalAddresses>('local_addresses', { port: port ?? null }),

  identityRename: (nickname) => invoke<Identity>('identity_rename', { nickname }),

  networkStatus: () => invoke<NetworkStatusView>('network_status'),

  peersList: () => invoke<PeerView[]>('peers_list'),

  netDiag: () => invoke<import('./models').NetDiag>('net_diag'),
  storageReplicaReport: () => invoke<import('./models').StorageReplicaReport>('storage_replica_report'),
  storageContributionGet: () =>
    invoke<import('./models').StorageContributionView>('storage_contribution_get'),
  storageContributionSet: (gb) =>
    invoke<import('./models').StorageContributionView>('storage_contribution_set', { gb }),
  storageGuardStatus: () =>
    invoke<import('./models').StorageGuardView>('storage_guard_status'),
  storageReplicaTransferAcceptGet: () =>
    invoke<boolean>('storage_replica_transfer_accept_get'),
  storageReplicaTransferAcceptSet: (enabled) =>
    invoke<boolean>('storage_replica_transfer_accept_set', { enabled }),
  storageReplicaTransferSend: (peerFp, contentId) =>
    invoke<string>('storage_replica_transfer_send', { peerFp, contentId }),
  resourceStatus: () =>
    invoke<import('./models').ResourceStatus>('resource_status'),
  resourceProbe: (input) =>
    invoke<import('./models').ResourceStatus>('resource_probe', {
      online: input.online,
      batteryPct: input.batteryPct,
      batteryCharging: input.batteryCharging,
    }),
  resourceSetLimits: (maxConcurrentOps, pauseBackground) =>
    invoke<import('./models').ResourceStatus>('resource_set_limits', {
      maxConcurrentOps,
      pauseBackground,
    }),
  devicesList: () => invoke<import('./models').DeviceView[]>('devices_list'),
  deviceSelfGet: () => invoke<import('./models').DeviceView | null>('device_self_get'),
  deviceSelfEnsure: (name) =>
    invoke<import('./models').DeviceView>('device_self_ensure', { name }),
  deviceRevoke: (deviceId, reason) =>
    invoke<import('./models').DeviceView>('device_revoke', {
      deviceId,
      reason: reason ?? null,
    }),
  deviceRemove: (deviceId) => invoke<void>('device_remove', { deviceId }),
  appsList: () => invoke<import('./models').InstalledAppView[]>('apps_list'),
  appsPermissionCatalog: () =>
    invoke<import('./models').AppPermissionView[]>('apps_permission_catalog'),
  appsPackageVerifyBytes: (fileName, bytesB64) =>
    invoke<import('./models').AppManifestView>('apps_package_verify_bytes', { fileName, bytesB64 }),
  appsInstallPackageBytes: (fileName, bytesB64, grant) =>
    invoke<import('./models').InstalledAppView>('apps_install_package_bytes', {
      fileName,
      bytesB64,
      grant,
    }),
  appsTrustPublisher: (publisherFp) => invoke<void>('apps_trust_publisher', { publisherFp }),
  appsUntrustPublisher: (publisherFp) =>
    invoke<boolean>('apps_untrust_publisher', { publisherFp }),
  appsGrant: (appId, permission) => invoke<void>('apps_grant', { appId, permission }),
  appsRevoke: (appId, permission) => invoke<void>('apps_revoke', { appId, permission }),
  appsUninstall: (appId) => invoke<void>('apps_uninstall', { appId }),
  storageIntegrityReport: (contentId, peerFp, kind, detail) =>
    invoke<{ content_id: string; peer_fp: string; replacement_peer: string | null }>(
      'storage_integrity_report',
      { contentId, peerFp, kind, detail },
    ),
  firewallStatus: () => invoke<import('./models').FirewallStatus>('network_firewall_status'),
  firewallAllow: () => invoke<import('./models').FirewallStatus>('network_firewall_allow'),
  openFirewallConsole: () => invoke<import('./models').FirewallStatus>('network_firmware_open_firewall'),
  webrtcReport: (info: string) => invoke('webrtc_report', { info }),

  updateCheck: () => invoke<import('./updater').UpdateInfo>('update_check', { force: false, boot: false }),
  updateCheckForce: () => invoke<import('./updater').UpdateInfo>('update_check', { force: true, boot: false }),
  updateCheckBoot: () => invoke<import('./updater').UpdateInfo>('update_check', { force: false, boot: true }),
  updateDownload: (name) => invoke<string>('update_download', { name }),
  updateApply: (path) => invoke<void>('update_apply', { path }),
  updateVerifyReady: (path: string) =>
    invoke<import('./updater').PendingUpdate>('update_verify_ready', { path }),
  updateTrustInfo: () => invoke<import('./updater').TrustInfo>('update_trust_info'),
  peerTrustInfo: () =>
    invoke<import('./updater').PeerTrustPolicyInfo>('peer_trust_info'),
  peerTrustPolicySet: (policy: string) => invoke<void>('peer_trust_policy_set', { policy }),
  updateAutoGet: () => invoke<boolean>('update_auto_get'),
  updateAutoSet: (enabled) => invoke<void>('update_auto_set', { enabled }),
  updateFlagGet: (key) => invoke<string | null>('update_flag_get', { key }),
  updateFlagSet: (key, value) => invoke<void>('update_flag_set', { key, value }),
  updateCleanup: () => invoke<number>('update_cleanup'),
  openReleasePage: (url) => invoke<void>('open_release_page', { url }),
  openExternal: (url) => invoke<void>('open_external', { url }),
  // Só o desktop tem janela própria: no Android o comando devolve erro honesto.
  openBotsWindow: () => invoke<void>('open_bots_window'),

  relayStatus: () => invoke<RelayLegStatus[]>('relay_status'),

  relayModeGet: () => invoke<RelayModeInfo>('relay_mode_get'),

  relayModeSet: (mode) => invoke<RelayModeInfo>('relay_mode_set', { mode }),

  connectAddr: (addr, expectedFp) =>
    invoke<void>('connect_addr', { addr, expectedFp: expectedFp ?? null }),

  disconnectPeer: (fp) => invoke<void>('disconnect_peer', { fp }),

  friendsList: (status) => invoke<FriendView[]>('friends_list', { status: status ?? null }),

  friendRequest: (peerFp) => invoke<FriendOutcome>('friend_request', { peerFp }),

  friendRespond: (peerFp, accept) => invoke<void>('friend_respond', { peerFp, accept }),

  friendRemove: (peerFp) => {
    if (!peerFp || peerFp.trim() === '') throw new Error('fingerprint inválido')
    return invoke<void>('friend_remove', { peerFp: peerFp.trim() })
  },

  friendBlock: (peerFp) => invoke<void>('friend_block', { peerFp }),

  friendUnblock: (peerFp) => invoke<void>('friend_unblock', { peerFp }),

  friendRequestsEnabled: () => invoke<boolean>('friend_requests_enabled'),

  friendRequestsSet: (enabled) => invoke<void>('friend_requests_set', { enabled }),

  callsFromStrangersAllowed: () => invoke<boolean>('calls_from_strangers_allowed'),

  callsFromStrangersSet: (allowed) => invoke<void>('calls_from_strangers_set', { allowed }),

  vaultChange: (oldPass, newPass) => invoke<void>('vault_change', { old: oldPass, new: newPass }),
  vaultSetup: (newPass) => invoke<void>('vault_setup', { new: newPass }),

  communitiesList: () => invoke<import('./models').CommunityView[]>('communities_list'),

  communityMembers: (communityId) =>
    invoke<import('./models').MemberPairing[]>('community_members', { communityId }),

  createCommunity: (name, channels, opts) => invoke<string>('create_community', {
    name,
    channels: channels.length ? channels : null,
    options: opts ?? null,
  }),

  communitySetMeta: (communityId, patch) => invoke<void>('community_set_meta', {
    communityId,
    description: patch.description ?? null,
    category: patch.category ?? null,
    icon: patch.icon ?? null,
  }),

  makeInvite: (communityId, memberFp) =>
    invoke<string>('make_invite', { communityId, memberFp: memberFp ?? null }),

  makeInviteLink: (communityId, memberFp) =>
    invoke<import('./models').InviteView>('make_invite_link', {
      communityId,
      memberFp: memberFp ?? null,
    }),

  joinCommunity: (token) => invoke<string>('join_community', { token }),

  joinPublicCommunity: (hostFp, communityId) =>
    invoke<string>('join_public_community', { hostFp, communityId }),

  communitySetPublic: (communityId, isPublic) =>
    invoke<void>('community_set_public', { communityId, isPublic }),

  communityRename: (communityId, name) => invoke<void>('community_rename', { communityId, name }),

  communityOwnerOffer: (communityId, toFp) =>
    invoke<void>('community_owner_offer', { communityId, toFp }),

  communityOwnerAccept: (communityId) =>
    invoke<void>('community_owner_accept', { communityId }),

  communityOwnerDecline: (communityId) =>
    invoke<void>('community_owner_decline', { communityId }),

  communityOwnerPending: (communityId) =>
    invoke<import('./models').OwnerTransferOffer | null>('community_owner_pending', { communityId }),

  sendChannelMessage: (communityId, channelId, body) =>
    invoke<StoredMessage>('send_channel_message', { communityId, channelId, body }),

  conversationsList: () => invoke<Conversation[]>('conversations_list'),

  conversationsOverview: () => invoke<ConversationOverview[]>('conversations_overview'),

  dmOpen: (peerFp, peerNick) => {
    if (!peerFp || typeof peerFp !== 'string' || peerFp.trim() === '') throw new Error('fingerprint inválido')
    return invoke<Conversation>('dm_open', { peerFp: peerFp.trim(), peerNick: peerNick ?? peerFp.trim() })
  },

  conversationDelete: (convId: string) => {
    if (!convId || convId.trim() === '') throw new Error('conversa inválida')
    return invoke<void>('delete_conversation', { convId: convId.trim() })
  },

  messagesList: (convId) => {
    if (!convId || convId.trim() === '') throw new Error('conversa inválida')
    return invoke<StoredMessage[]>('messages_list', { convId: convId.trim() })
  },

  messageSend: (convId, body) => {
    if (!convId || convId.trim() === '') throw new Error('conversa inválida — selecione um amigo aceito')
    if (!body || body.trim() === '') throw new Error('mensagem vazia')
    return invoke<StoredMessage>('message_send', { convId: convId.trim(), body })
  },

  messageResend: (msgId) => {
    if (!msgId || msgId.trim() === '') throw new Error('mensagem inválida')
    return invoke<StoredMessage>('message_resend', { msgId: msgId.trim() })
  },

  sendTyping: async (convId) => {
    try { await invoke<void>('send_typing', { convId }) } catch {  }
  },

  subscribe: (cb) => {
    const un = listen<EngineEvent>('distorrent://event', (e) => cb(normalizeNativeEvent(e.payload)))
    return () => {
      un.then((f) => f()).catch(() => {})
    }
  },

  privacyGet: () => invoke<PrivacySettings>('privacy_get'),

  privacySet: (mode: PrivacyMode) => invoke<PrivacySettings>('privacy_set', { mode }),

  proxyAddrGet: (mode) => invoke<import('./models').ProxyConfig>('proxy_addr_get', { mode: mode ?? null }),

  proxyAddrSet: (addr, mode) => invoke<void>('proxy_addr_set', { addr, mode: mode ?? null }),

  proxyTest: (addr) => invoke<number>('proxy_test', { addr }),

  vaultExport: () => invoke<{ identity: Identity; vault_blob: string }>('vault_export'),
  vaultImport: (identityJson: string, vaultBlob: string) => invoke<Identity>('vault_import', { identityJson: identityJson, vaultBlob: vaultBlob }),
  migrationHostStart: () => invoke<import('./models').MigrationHostStart>('migration_host_start'),
  migrationHostStatus: (hostId) => invoke<import('./models').MigrationHostStatus>('migration_host_status', { hostId }),
  migrationHostConfirm: (hostId) => invoke<Identity>('migration_host_confirm', { hostId }),
  migrationHostCancel: (hostId) => invoke<void>('migration_host_cancel', { hostId }),
  migrationSourceSend: (code, hostId) => invoke<import('./models').MigrationSendResult>('migration_source_send', { code, hostId: hostId ?? null }),
  accountsList: () => invoke<import('./models').SavedAccount[]>('accounts_list'),
  accountSaveImported: (identityJson: string, vaultBlob: string) => invoke<void>('account_save_imported', { identityJson: identityJson, vaultBlob: vaultBlob }),
  accountSwitch: (fingerprint: string) => invoke<Identity>('account_switch', { fingerprint }),
  accountRemoveImported: (fingerprint: string) => invoke<void>('account_remove_imported', { fingerprint }),

  channelCreate: async (cid, name, opts) => {
    const row = await invoke<{ id: string }>('channel_create', { communityId: cid, name, topic: opts?.topic ?? null, category: opts?.category ?? null, kind: opts?.kind ?? null })
    return typeof row === 'string' ? row : (row as any).id ?? String(row)
  },
  channelDelete: (cid, channelId) =>
    invoke<void>('channel_delete', { communityId: cid, channelId: channelId }),
  channelRename: (cid, channelId, newName) =>
    invoke<void>('channel_rename', { communityId: cid, channelId: channelId, newName: newName }),
  channelSetTopic: (cid, channelId, topic) =>
    invoke<void>('channel_set_topic', { communityId: cid, channelId: channelId, topic }),
  channelSetCategory: (cid, channelId, category) =>
    invoke<void>('channel_set_category', { communityId: cid, channelId: channelId, category }),
  channelList: (cid) =>
    invoke<ChannelMeta[]>('channel_list', { communityId: cid }),

  roleCreate: async (cid, data) => {
    const row = await invoke<{ id: string }>('role_create', { communityId: cid, name: data.name, color: data.color, permissions: data.permissions, hoist: data.hoist, mentionable: data.mentionable })
    return typeof row === 'string' ? row : (row as any).id ?? String(row)
  },
  roleUpdate: (cid, roleId, patch) =>
    invoke<void>('role_update', { communityId: cid, roleId: roleId, name: patch.name ?? null, color: patch.color ?? null, permissions: patch.permissions ?? null, hoist: patch.hoist ?? null, mentionable: patch.mentionable ?? null, position: patch.position ?? null }),
  roleDelete: (cid, roleId) =>
    invoke<void>('role_delete', { communityId: cid, roleId: roleId }),
  rolesList: (cid) =>
    invoke<RoleView[]>('roles_list', { communityId: cid }),
  memberRoles: (cid, fp) =>
    invoke<string[]>('member_roles', { communityId: cid, fp }),
  memberAssignRole: (cid, fp, roleId) =>
    invoke<void>('member_assign_role', { communityId: cid, fp, roleId: roleId }),
  memberUnassignRole: (cid, fp, roleId) =>
    invoke<void>('member_unassign_role', { communityId: cid, fp, roleId: roleId }),
  memberKick: (cid, fp) =>
    invoke<void>('member_kick', { communityId: cid, fp }),

  botCreate: async (cid, data) => {
    const row = await invoke<{ id: string }>('bot_create', { communityId: cid, name: data.name, avatar: data.avatar ?? null, roleId: data.roleId ?? null })
    return typeof row === 'string' ? row : (row as any).id ?? String(row)
  },
  botUpdate: (cid, botId, patch) =>
    invoke<void>('bot_update', { communityId: cid, botId: botId, name: patch.name ?? null, avatar: patch.avatar ?? null, roleId: patch.roleId === undefined ? null : (patch.roleId ?? ''), online: patch.online ?? null, config: patch.config ?? null, perms: patch.perms ?? null, webhookSecret: patch.webhookSecret === undefined ? null : (patch.webhookSecret ?? '') }),
  /** Só diz se há assinatura configurada: o segredo nunca sai do backend. */
  botWebhookSecretSet: (cid, botId) =>
    invoke<boolean>('bot_webhook_secret_set', { communityId: cid, botId }),
  botDelete: (cid, botId) =>
    invoke<void>('bot_delete', { communityId: cid, botId: botId }),
  botsList: (cid) =>
    invoke<BotView[]>('bots_list', { communityId: cid }),
  botPostMessage: (cid, channelId, botId, body) =>
    invoke<StoredMessage>('bot_post_message', { communityId: cid, channelId, botId, body }),
  botRegenToken: (cid, botId) =>
    invoke<string>('bot_regen_token', { communityId: cid, botId }),
  botAdmin: (cid, botId, action, target, reason, number, channel) =>
    invoke<string>('bot_admin', {
      communityId: cid,
      botId,
      action,
      target,
      reason,
      number,
      channel: channel ?? null,
    }),
  botLogAppend: (cid, botId, level, message) =>
    invoke<void>('bot_log_append', { communityId: cid, botId, level, message }),
  botLogs: (cid, botId, limit) =>
    invoke<BotLogView[]>('bot_logs', { communityId: cid, botId, limit: limit ?? null }),
  botLogsClear: (cid, botId) => invoke<number>('bot_logs_clear', { communityId: cid, botId }),
  botVarGet: (cid, botId, key) =>
    invoke<string | null>('bot_var_get', { communityId: cid, botId, key }),
  botVarSet: (cid, botId, key, value) =>
    invoke<void>('bot_var_set', { communityId: cid, botId, key, value }),
  botVarsList: (cid, botId) =>
    invoke<[string, string][]>('bot_vars_list', { communityId: cid, botId }),
  botMusicSave: (cid, botId, name, bytesB64) =>
    invoke<{ id: string; name: string; bytes: number; ext: string }>('bot_music_save', {
      communityId: cid,
      botId,
      name,
      bytesB64,
    }),
  botMusicRead: (id) => invoke<string>('bot_music_read', { id }),
  botMusicDelete: (id) => invoke<boolean>('bot_music_delete', { id }),
  botConfigValidate: (config) => invoke<Record<string, unknown>>('bot_config_validate', { config }),
  botWarningsList: (cid, fp) => invoke<WarnView[]>('bot_warnings_list', { communityId: cid, fp }),
  botBridgeStart: (cid, botId, port) =>
    invoke<BotBridgeInfo>('bot_bridge_start', { communityId: cid, botId, port: port ?? null }),
  botBridgeStop: (cid, botId) => invoke<boolean>('bot_bridge_stop', { communityId: cid, botId }),
  botBridgeStatus: (cid, botId) =>
    invoke<BotBridgeStatus | null>('bot_bridge_status', { communityId: cid, botId }),
  botBridgeList: () => invoke<BotBridgeInfo[]>('bot_bridge_list'),
  botAudioOpen: (cid, botId) =>
    invoke<boolean>('bot_audio_open', { communityId: cid, botId }),
  /** Pedidos de entrada na call feitos por bots (consumido uma vez). */
  botCallTake: () => invoke<[string, string][]>('bot_call_take'),
  /** Puxa frames de PCM (i16 48 kHz mono, base64) do bot para tocar. */
  botAudioDrain: (cid, botId, max) =>
    invoke<string[]>('bot_audio_drain', { communityId: cid, botId, max: max ?? null }),
  botAudioPush: (cid, botId, pcmB64, gain) =>
    invoke<{ accepted: number; dropped: number; delivered: string; to_call: boolean }>(
      'bot_audio_push',
      { communityId: cid, botId, pcmB64, gain: gain ?? null },
    ),
  botAudioStatus: (cid, botId) =>
    invoke<{ accepted: number; dropped: number; delivered: string } | null>('bot_audio_status', {
      communityId: cid,
      botId,
    }),
  botAudioClose: (cid, botId) =>
    invoke<boolean>('bot_audio_close', { communityId: cid, botId }),
  botFolderRead: (dir) => invoke<BotFolderInfo>('bot_folder_read', { dir }),
  botZipRead: (zipPath) => invoke<BotFolderInfo>('bot_zip_read', { zipPath }),
  botZipSave: (fileName, bytesB64) =>
    invoke<string>('bot_zip_save', { fileName, bytesB64 }),
  botPluginStart: (cid, botId, dir, run) =>
    invoke<BotPluginStatus>('bot_plugin_start', { communityId: cid, botId, dir, run }),
  botPluginStop: (cid, botId) => invoke<boolean>('bot_plugin_stop', { communityId: cid, botId }),
  botPluginStatus: (cid, botId) =>
    invoke<BotPluginStatus | null>('bot_plugin_status', { communityId: cid, botId }),
  botPluginList: () => invoke<BotPluginStatus[]>('bot_plugin_list'),
  httpFetch: (url, method, headers, body, timeoutMs, allowPrivate) => {
    return invoke<{ status: number; body_b64: string; body_text: string | null; truncated: boolean }>('http_fetch', {
      url, method,
      headers: Object.entries(headers ?? {}),
      body: body ?? null,
      timeoutMs,
      allowPrivate: allowPrivate === true,
    }).then((r) => {
      let out: string
      if (typeof r.body_text === 'string') out = r.body_text
      else {
        try { out = atob(r.body_b64) } catch { out = '' }
      }
      return { status: r.status, body: out }
    })
  },

  createGroup: (title, members) => invoke<Conversation>('create_group', { title, members }),
  groupMembers: (cid) => invoke<[string, string][]>('group_members', { convId: cid }),

  groupOwner: (cid) => invoke<string | null>('group_owner', { convId: cid }),
  groupPairNow: (cid) => invoke<void>('group_pair_now', { convId: cid }),
  communityPairNow: (cid) => invoke<void>('community_pair_now', { communityId: cid }),
  communitySyncNow: (cid) => invoke<void>('community_sync_now', { communityId: cid }),
  groupAdd: (cid, fp) => invoke<void>('group_add', { convId: cid, fp }),
  groupRemove: (cid, fp) => invoke<void>('group_remove', { convId: cid, fp }),
  groupRename: (cid, title) => invoke<void>('group_rename', { convId: cid, title }),
  groupLeave: (cid) => invoke<void>('group_leave', { convId: cid }),
  groupDelete: (cid) => invoke<void>('group_delete', { convId: cid }),
  groupDeleteLocal: (cid) => invoke<void>('group_delete_local', { convId: cid }),
  callRoomPublish: (callId, convId, kind, participants) =>
    invoke<void>('call_room_publish', { callId, convId, kind, participants }),
  callRoomClose: (convId) => invoke<void>('call_room_close', { convId }),
  callRoomLeave: (convId) => invoke<void>('call_room_leave', { convId }),
  callRoomJoin: (convId, kind) =>
    invoke<[string, string[]]>('call_room_join', { convId, kind }),
  callRoomsList: () => invoke<any[]>('call_rooms_list').catch(() => []),
  callInvite: (targetFp, kind, group) => invoke<string>('call_invite', { targetFp: targetFp, kind, group: group ?? false }),
  callRingRetry: (callId, targetFp, kind, group) => invoke<void>('call_ring_retry', { callId, targetFp, kind, group: group ?? false }),
  callAccept: (callId, fromFp) => invoke<void>('call_accept', { callId: callId, fromFp: fromFp }),
  callReject: (callId, fromFp, reason) => invoke<void>('call_reject', { callId: callId, fromFp: fromFp, reason }),
  callEnd: (callId) => invoke<void>('call_end', { callId: callId }),
  callOffer: (targetFp, callId, sdp) => invoke<void>('call_offer', { targetFp: targetFp, callId: callId, sdp }),
  callAnswer: (targetFp, callId, sdp) => invoke<void>('call_answer', { targetFp: targetFp, callId: callId, sdp }),
  callIce: (targetFp, callId, candidate, mid) => invoke<void>('call_ice', { targetFp: targetFp, callId: callId, candidate, mid }),
  callAddParticipant: (targetFp, callId, fp, kind) => invoke<void>('call_add_participant', { targetFp, callId, fp, kind }),
  soundShareOffer: (targetFp, offer) => invoke<void>('sound_share_offer', { targetFp, ...offer }),
  soundShareRespond: (targetFp, callId, transferId, accepted) =>
    invoke<void>('sound_share_respond', { targetFp, callId, transferId, accepted }),
  soundShareChunk: (targetFp, callId, transferId, index, dataB64) =>
    invoke<void>('sound_share_chunk', { targetFp, callId, transferId, index, dataB64 }),
  screenShareOffer: (targetFp, callId, sdp) => invoke<void>('screen_share_offer', { targetFp, callId, sdp }),
  screenShareAnswer: (targetFp, callId, sdp) => invoke<void>('screen_share_answer', { targetFp, callId, sdp }),
  voiceJoin: (cid, ch) => invoke<void>('voice_join', { communityId: cid, channelId: ch }),
  voiceLeave: (cid, ch) => invoke<void>('voice_leave', { communityId: cid, channelId: ch }),
  voiceState: (cid,ch,muted,deafened) => invoke<void>('voice_state', { communityId: cid, channelId: ch, muted, deafened }),
  voiceStates: (cid,ch) => invoke<[string,boolean,boolean][]>('voice_states', { communityId: cid, channelId: ch }).catch(()=>[]),
  fileAnnounce: (fid, name, size, chunks, hash, chunkHashes?: string[], communityId?: string) => invoke<void>('file_announce', { fileId: fid, name, size, chunks, hash, chunkHashes: chunkHashes ?? null, communityId: communityId ?? null }),
  fileRequestChunk: (fid,idx,holder) => invoke<void>('file_request_chunk', { fileId: fid, index: idx, holderFp: holder }),
  fileSendChunk: (target,fid,idx,b64) => invoke<void>('file_send_chunk', { targetFp: target, fileId: fid, index: idx, dataB64: b64 }),
  fileRecoveryRegister: (fid, name, size, chunks, hash, ownerFp) =>
    invoke<boolean>('file_recovery_register', { fileId: fid, name, size, chunks, hash, ownerFp }),
  fileRecoveryPlan: (fid, missing) =>
    invoke<import('./models').FileRecoveryPlan>('file_recovery_plan', { fileId: fid, missing }),
  fileRecoveryRequest: (fid, holder, indices) =>
    invoke<number>('file_recovery_request', { fileId: fid, holderFp: holder, indices }),
  spoolBegin: (fid, size, name) => invoke<{ have: number; bitmap_b64: string; dir: string }>('spool_begin', { fileId: fid, size, name }),
  spoolPut: (fid, idx, dataB64, size) => invoke<number>('spool_put', { fileId: fid, index: idx, dataB64, size }),
  spoolPutBatch: (fid, size, entries) => invoke<number>('spool_put_batch', { fileId: fid, size, entries }),
  spoolGet: (fid, idx, size) => invoke<string | null>('spool_get', { fileId: fid, index: idx, size }),
  spoolBitmap: (fid, size) => invoke<{ have: number; bitmap_b64: string; dir: string }>('spool_bitmap', { fileId: fid, size }),
  spoolFinish: (fid, name, size, expectBlake3, sourceFp) =>
    invoke<string>('spool_finish', {
      fileId: fid,
      name,
      size,
      expectBlake3: expectBlake3 ?? null,
      sourceFp: sourceFp ?? null,
    }),
  spoolDiscard: (fid) => invoke<void>('spool_discard', { fileId: fid }),
  spoolStats: () => invoke<{ bytes: number; entries: number }>('spool_stats'),
  spoolGc: () => invoke<number>('spool_gc'),
  downloadDirGet: () => invoke<import('./models').DownloadDirView>('download_dir_get'),
  downloadDirSet: (path) => invoke<import('./models').DownloadDirView>('download_dir_set', { path }),
  downloadDirReset: () => invoke<import('./models').DownloadDirView>('download_dir_reset'),
  downloadDirBrowse: (path) => invoke<import('./models').DownloadBrowseView>('download_dir_browse', { path: path ?? null }),
  downloadDirOpen: (path) => invoke<void>('download_dir_open', { path: path ?? null }),
  downloadDirSpace: (path) =>
    invoke<{ free_bytes: number; total_bytes: number }>('download_dir_space', { path: path ?? null }),
  seedRegister: (fileId, name, size, hash, path) =>
    invoke<import('./models').SeedEntryView>('seed_register', { fileId, name, size, hash, path }),
  seedUnregister: (fileId) => invoke<void>('seed_unregister', { fileId }),
  seedList: () => invoke<import('./models').SeedEntryView[]>('seed_list'),
  seedReadChunk: (fileId, index, size) => invoke<string | null>('seed_read_chunk', { fileId, index, size }),
  cacheGetTtl: () => invoke<number>('cache_get_ttl'),
  cacheSetTtl: (days) => invoke<void>('cache_set_ttl', { days }),

  serverRulesGet: (cid) => invoke<ServerRules>('server_rules_get', { communityId: cid }),
  serverRulesSet: (rules) => invoke<void>('server_rules_set', { rules }),
  auditList: (cid, limit, beforeCreatedAt, beforeId, query, fromMs, toMs, action) => invoke<AuditEntry[]>('audit_list', { communityId: cid, limit: limit ?? null, beforeCreatedAt: beforeCreatedAt ?? null, beforeId: beforeId ?? null, query: query ?? null, fromMs: fromMs ?? null, toMs: toMs ?? null, action: action ?? null }),
  reputationGet: (fp) => invoke<[string, number, number]>('reputation_get', { fp })
    .then(([trust, score, reports]) => ({ trust: trust as ReputationView['trust'], score, reports })),
  safetyNumber: (peerFp) => invoke<string>('safety_number', { peerFp }),
  moderate: (cid, action: ModerationAction, target, reason) =>
    invoke<void>('moderate', { communityId: cid, action, target, reason: reason ?? null }),
  reportUser: (targetFp, communityId, reason) =>
    invoke<void>('report_user', { targetFp, communityId: communityId ?? null, reason: reason ?? null }),
  validateName: (kind: NameKind, raw, existing) =>
    invoke<NameCheckView>('validate_name', { kind, raw, existing: existing ?? null }),
  randomName: () => invoke<string>('random_name'),

  stormvaultExport: (password, opts) =>
    invoke<import('./models').StormVaultExportResult>('stormvault_export', {
      password, includeSecret: opts?.includeSecret ?? true, maxMessages: opts?.maxMessages ?? null,
    }),
  stormvaultImportFile: (contentB64, password) =>
    invoke<import('./models').VaultImportReport>('stormvault_import', { contentB64, password }),
  stormvaultBackupsList: () => invoke<import('./models').VaultBackupInfo[]>('stormvault_backups_list'),
  stormvaultBackupNow: () => invoke<import('./models').VaultBackupInfo>('stormvault_backup_now'),
  stormvaultBackupRestore: (file) =>
    invoke<import('./models').VaultImportReport>('stormvault_backup_restore', { file }),
  stormvaultBackupSetRetention: (days) => invoke<void>('stormvault_backup_set_retention', { days }),
  stormvaultBackupGetRetention: () => invoke<number>('stormvault_backup_get_retention'),
  vaultWipe: (confirm) => invoke<import('./models').WipeReport>('vault_wipe', { confirm }),
  messagesWindow: (convId, beforeTs, limit) => {
    if (!convId || convId.trim() === '') throw new Error('conversa inválida')
    return invoke<StoredMessage[]>('messages_window', { convId: convId.trim(), beforeTs: beforeTs ?? null, limit })
  },
  metricsSnapshot: () => invoke<Record<string, unknown>>('metrics_snapshot'),
  peerRtt: (fp) => invoke<number | null>('peer_rtt', { fp }),
  cacheGet: (key) => invoke<string | null>('cache_get', { key }),
  cachePut: (key, dataB64) => invoke<void>('cache_put', { key, dataB64 }),
  cacheDelete: (key) => invoke<void>('cache_delete', { key }),
  cacheStats: () => invoke<import('./models').CacheStats>('cache_stats'),
  cacheSetCap: (capMb) => invoke<void>('cache_set_cap', { capMb }),
  mediaSafetyGet: () => invoke<import('./models').MediaSafetySettings>('media_safety_get'),
  mediaSafetySet: (stripExif, blockExecutables) =>
    invoke<void>('media_safety_set', { stripExif, blockExecutables }),
  retentionGet: () =>
    invoke<import('./models').RetentionSettings>('retention_get'),
  retentionSet: (days, servers, groups, dms) =>
    invoke<import('./models').RetentionSettings>('retention_set', {
      days,
      servers,
      groups,
      dms,
    }),
  retentionRun: () => invoke<number>('retention_run'),
  retentionServerGet: () =>
    invoke<import('./models').RetentionServerOverride[]>('retention_server_get'),
  retentionServerSet: (communityId, days) =>
    invoke<import('./models').RetentionServerOverride[]>('retention_server_set', {
      communityId,
      days,
    }),

  voiceMediaAvailable: () => invoke<boolean>('voice_media_available'),
  voiceMediaStats: (callId) => invoke<VoiceMediaStats | null>('voice_media_stats', { callId }),
  voiceSetMuted: (callId, muted) => invoke<void>('voice_set_muted', { callId, muted }),
  voiceSetDeafened: (callId, deafened) => invoke<void>('voice_set_deafened', { callId, deafened }),
  voiceHangup: (callId) => invoke<void>('voice_hangup', { callId }),
  voiceVideoStart: (callId, peerFp, source, monitorId) =>
    invoke<string>('voice_video_start', { callId, peerFp, source, monitorId: monitorId ?? null }),
  voiceVideoStop: (callId, peerFp) => invoke<void>('voice_video_stop', { callId, peerFp }),
  voiceVideoFrame: (callId, peerFp, sinceSeq) =>
    invoke<import('./models').NativeVideoFrame | null>('voice_video_frame', { callId, peerFp, sinceSeq: sinceSeq ?? null }),
  voiceMicTestStart: () => invoke<number>('voice_mic_test_start'),
  voiceMicTestLevel: (testId) => invoke<number>('voice_mic_test_level', { testId }),
  voiceMicTestStop: (testId) => invoke<void>('voice_mic_test_stop', { testId }),
  voiceMicName: () => invoke<string>('voice_mic_name'),
  react: (convId, msgId, emoji, superReact) =>
    invoke<boolean>('social_react', { convId, msgId, emoji, superReact: !!superReact }),
  reactions: (msgId) => invoke<ReactionSummary[]>('social_reactions', { msgId }),
  reactionsBulk: (msgIds) => invoke<ReactionSummary[]>('social_reactions_bulk', { msgIds }),
  reply: (convId, msgId, replyTo) => invoke<void>('social_reply', { convId, msgId, replyTo }),
  editMessage: (convId, msgId, body) => invoke<void>('social_edit', { convId, msgId, body }),
  deleteMessage: (convId, msgId) => invoke<void>('social_delete', { convId, msgId }),
  pin: (convId, msgId, pinned) => invoke<void>('social_pin', { convId, msgId, pinned }),
  pins: (convId) => invoke<MsgMetaView[]>('social_pins', { convId }),
  metaBulk: (msgIds) => invoke<MsgMetaView[]>('social_meta_bulk', { msgIds }),
  effectiveBodies: (msgIds) => invoke<[string, string][]>('social_bodies', { msgIds }),
  forward: (srcMsgId, targetConv, targetChannel, fromLabel) =>
    invoke<StoredMessage>('social_forward', { srcMsgId, targetConv, targetChannel, fromLabel }),

  readSet: (convId, ts) => invoke<void>('read_set', { convId, ts }),
  readAll: () => invoke<ReadCursor[]>('read_all'),
  unreadCount: (convId) => invoke<number>('unread_count', { convId }),
  unreadMentions: () => invoke<number>('unread_mentions'),
  dmIntroState: (convId) => invoke<import('./models').DmIntroState>('dm_intro_state', { convId }),

  presenceSet: (status, custom, customEmoji) =>
    invoke<void>('presence_set', { status, custom, customEmoji }),
  presenceVisibilityGet: () =>
    invoke<PresenceVisibility>('presence_visibility_get'),
  presenceVisibilitySet: (visibility) =>
    invoke<PresenceVisibility>('presence_visibility_set', { visibility }),
  deviceSelfPresenceUpdate: (deviceId, sessionId, status) =>
    invoke<void>('device_self_presence_update', { deviceId, sessionId, status }),
  presenceAggregated: (fp) =>
    invoke<AggregatedPresenceView>('presence_aggregated', { fp }),

  backgroundPrefs: () => invoke<import('./models').BackgroundPrefsView>('background_prefs_get'),
  backgroundPrefsSet: (patch) => invoke<void>('background_prefs_set', {
    closeToTray: patch.closeToTray ?? null,
    startMinimized: patch.startMinimized ?? null,
  }),
  autostartGet: () => invoke<boolean>('autostart_get'),
  autostartSet: (enabled) => invoke<boolean>('autostart_set', { enabled }),
  autostartEnsure: () => invoke<boolean>('autostart_ensure'),
  notificationShow: (a) => invoke<void>('notification_show', {
    id: a.id,
    title: a.title,
    body: a.body,
    conversation: a.conversation ?? null,
    silent: a.silent ?? false,
  }),
  notificationCancel: (id) => invoke<void>('notification_cancel', { id }),
  notificationCancelAll: () => invoke<void>('notification_cancel_all'),
  notificationPermission: () => invoke<string>('notification_permission_state'),
  notificationRequestPermission: () => invoke<string>('notification_request_permission'),
  notifyPrefsSet: (system, preview, policy) =>
    invoke<void>('notify_prefs_set', { system, preview, policy: policy ?? null }),
  notifyUiAlive: () => invoke<void>('notify_ui_alive'),
  backgroundServiceSet: async (on: boolean) => {
    if (!isAndroidRuntime()) return false
    try {
      const { invoke } = await import('@tauri-apps/api/core')
      const r = await invoke<{ rodando?: boolean }>(
        on ? 'plugin:bgservice|start' : 'plugin:bgservice|stop',
      )
      return !!r?.rodando
    } catch {
      return false
    }
  },
  callPendingAction: async () => {
    if (!isAndroidRuntime()) return { action: '', call_id: '' }
    try {
      const { invoke } = await import('@tauri-apps/api/core')
      const r = await invoke<{ action?: string; call_id?: string }>('plugin:callnotif|pendingAction')
      return { action: r?.action ?? '', call_id: r?.call_id ?? '' }
    } catch {
      return { action: '', call_id: '' }
    }
  },
  callNotifyShow: async (callId: string, title: string, body: string) => {
    if (!isAndroidRuntime()) return
    const { invoke } = await import('@tauri-apps/api/core')
    await invoke('plugin:callnotif|show', { callId, title, body })
  },
  callNotifyCancel: async (callId: string) => {
    if (!isAndroidRuntime()) return
    const { invoke } = await import('@tauri-apps/api/core')
    await invoke('plugin:callnotif|cancel', { callId })
  },
  appShowWindow: () => invoke<void>('app_show_window'),
  appHideToTray: () => invoke<void>('app_hide_to_tray'),
  hideShareBar: async () => {
    if (!isAndroidRuntime()) {
      try { await invoke<boolean>('hide_share_bar') } catch {  }
    }
  },
  shareBarWatch: async (ativo: boolean) => {
    if (!isAndroidRuntime()) {
      try { await invoke<void>('share_bar_watch', { ativo }) } catch {  }
    }
  },
  windowToggleFullscreen: () => invoke<boolean>('window_toggle_fullscreen'),
  appQuit: async () => {
    if (isAndroidRuntime()) {
      try { await invoke<void>('plugin:bgservice|stop') } catch {  }
      try { await invoke<void>('plugin:callfg|stop') } catch {  }
    }
    return invoke<void>('app_quit')
  },
  backgroundSetConnection: (state, onlinePeers, unread) =>
    invoke<void>('background_set_connection', { stateLabel: state, onlinePeers, unread: unread ?? null }),
  presenceList: () => invoke<PresenceView[]>('presence_list'),
  presenceGet: (fp) => invoke<PresenceView>('presence_get', { fp }),
  profileSet: (p) => invoke<ProfileView>('profile_set', { ...p }),
  profileGet: (fp) => invoke<ProfileView>('profile_get', { fp }),
  profileList: () => invoke<ProfileView[]>('profile_list'),
  profileSyncNow: () => invoke<void>('profile_sync_now'),
  nicknameSet: (communityId, fp, nickname) => invoke<void>('nickname_set', { communityId, fp, nickname }),
  nicknameGet: (communityId, fp) => invoke<string>('nickname_get', { communityId, fp }),

  searchMessages: (q) => invoke<SearchHit[]>('message_search', { q }),
  messagesAround: (convId, ts, limit) => invoke<StoredMessage[]>('messages_around', { convId, ts, limit }),
  messageReceipts: (msgIds) =>
    invoke<Array<[string, string, number]>>('message_receipts', { msgIds }).catch(() => []),

  threadCreate: (communityId, parentChannel, name, kind = 'thread', tags = '') =>
    invoke<ThreadView>('thread_create', { communityId, parentChannel, name, kind, tags }),
  threadList: (communityId, parentChannel) => invoke<ThreadView[]>('thread_list', { communityId, parent: parentChannel }),
  threadMessages: (threadId, limit = 200) => invoke<StoredMessage[]>('thread_messages', { threadId, limit }),
  threadSend: (communityId, threadId, body) => invoke<StoredMessage>('thread_send', { communityId, threadId, body }),
  threadArchive: (threadId, archived) => invoke<void>('thread_archive', { threadId, archived }),

  ban: (communityId, fp, untilMs, reason) => invoke<void>('member_ban', { communityId, fp, untilMs, reason }),
  unban: (communityId, fp) => invoke<void>('member_unban', { communityId, fp }),
  timeout: (communityId, fp, untilMs, reason) => invoke<void>('member_timeout', { communityId, fp, untilMs, reason }),
  banList: (communityId) => invoke<BanView[]>('ban_list', { communityId }),
  timeoutList: (communityId) => invoke<BanView[]>('timeout_list', { communityId }),
  channelCfgSet: (communityId, channelId, slowmodeSecs, nsfw) =>
    invoke<void>('channel_cfg_set', { communityId, channelId, slowmodeSecs, nsfw }),
  channelCfgGet: (channelId) => invoke<[number, boolean]>('channel_cfg_get', { channelId }),

  pollCreate: (communityId, channelId, question, options, multi, endsAt) =>
    invoke<PollView>('poll_create', { communityId, channelId, question, options, multi, endsAt }),
  pollList: (communityId, channelId) => invoke<PollView[]>('poll_list', { communityId, channelId }),
  pollVote: (communityId, channelId, pollId, optionIdx) =>
    invoke<void>('poll_vote', { communityId, channelId, pollId, optionIdx }),
  pollTally: async (pollId) => {
    const [counts, total, mine] = await invoke<[number[], number, number[]]>('poll_tally', { pollId })
    return { counts, total, mine }
  },

  eventUpsert: (ev) => invoke<void>('event_upsert', { ev }),
  eventList: (communityId) => invoke<EventView[]>('event_list', { communityId }),
  eventInterest: (communityId, eventId) => invoke<void>('event_interest', { communityId, eventId }),
  eventDelete: (communityId, eventId) => invoke<void>('event_delete', { communityId, eventId }),

  emojiUpsert: (e) => invoke<void>('emoji_upsert', { e }),
  emojiList: (communityId) => invoke<EmojiView[]>('emoji_list', { communityId }),
  emojiDelete: (communityId, id) => invoke<void>('emoji_delete', { communityId, id }),

  bookmarkSet: (convId, name, payload) => invoke<void>('bookmark_set', { convId, name, payload }),
  bookmarkList: (convId) => invoke<[string, string][]>('bookmark_list', { convId }),
}

const NATIVE_EV_ALIASES: Record<string, EngineEvent['type']> = {
  file_announce_ev: 'file_announce',
  file_chunk_request_ev: 'file_chunk_request',
  file_chunk_data_ev: 'file_chunk_data',
  call_accepted_ev: 'call_accepted',
  call_ringing_ev: 'call_ringing',
  call_offer_ev: 'call_offer',
  call_answer_ev: 'call_answer',
  call_ice_ev: 'call_ice',
  screen_share_offer_ev: 'screen_share_offer',
}

function normalizeNativeEvent(ev: EngineEvent): EngineEvent {
  const t = (ev as { type: string }).type
  const alias = NATIVE_EV_ALIASES[t]
  if (!alias) return ev
  return { ...(ev as Record<string, unknown>), type: alias } as EngineEvent
}
