import {
  BOT_ADMIN_ACTIONS,
  botIsActive,
  channelInScope,
  parseBotConfig,
} from './botCommands.ts'
import type { BotView } from './models'

/** Ações administrativas que fazem sentido para um membro específico. */
const MEMBER_ACTIONS = new Set([
  'ban',
  'unban',
  'kick',
  'mute',
  'unmute',
  'warn',
  'warnings',
  'warnings_clear',
])

export interface CallMenuAppCommand {
  label: string
  /** Mensagem pronta para o canal; o bot a interpreta como comando. */
  message: string
}

export interface CallMenuApp {
  id: string
  name: string
  commands: CallMenuAppCommand[]
}

/**
 * Monta o submenu "Apps" a partir dos bots do servidor. Só entram comandos
 * administrativos ligados a um membro e já configurados no bot; nada é
 * inventado quando o bot não declara o comando.
 */
export function menuAppsForBots(
  bots: BotView[] | null | undefined,
  targetFp: string,
  channelId?: string | null,
): CallMenuApp[] {
  if (!Array.isArray(bots) || !targetFp) return []
  const apps: CallMenuApp[] = []
  for (const bot of bots) {
    if (!bot?.id || !bot.config) continue
    if (!botIsActive(bot.online)) continue
    const config = parseBotConfig(bot.config)
    if (!config) continue
    if (channelId && !channelInScope(config, channelId)) continue
    const commands: CallMenuAppCommand[] = []
    for (const cmd of config.commands) {
      if (cmd.enabled === false || !cmd.admin) continue
      if (!MEMBER_ACTIONS.has(cmd.admin)) continue
      const def = BOT_ADMIN_ACTIONS.find((a) => a.action === cmd.admin)
      commands.push({
        label: cmd.description?.trim() || def?.label || `/${cmd.name}`,
        message: `${config.prefix}${cmd.name} ${targetFp}`,
      })
      if (commands.length >= 8) break
    }
    if (commands.length > 0) {
      apps.push({ id: bot.id, name: bot.name, commands })
    }
  }
  return apps
}
