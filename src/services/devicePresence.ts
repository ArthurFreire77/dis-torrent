// Regras de apresentação da presença por aparelho (Parte 15). Nada aqui
// inventa estado: só traduz o que o core agregou e a idade do carimbo.
import type { PresenceStatus, PresenceVisibility } from './models'
import { presenceFreshness, type PresenceFreshness } from './socialRules.ts'

export interface PresenceVisibilityOption {
  value: PresenceVisibility
  label: string
  hint: string
}

export const PRESENCE_VISIBILITY_OPTIONS: PresenceVisibilityOption[] = [
  {
    value: 'contacts',
    label: 'Contatos',
    hint: 'Amigos aceitos, membros de grupos e de servidores em comum.',
  },
  {
    value: 'friends',
    label: 'Só amigos',
    hint: 'Apenas amizades aceitas veem seu status.',
  },
  {
    value: 'nobody',
    label: 'Ninguém',
    hint: 'Os contatos recebem offline; ninguém vê seu status escolhido.',
  },
]

export function presenceVisibilityLabel(value: PresenceVisibility): string {
  return PRESENCE_VISIBILITY_OPTIONS.find((o) => o.value === value)?.label ?? 'Contatos'
}

export function devicePresenceState(
  updatedAt: number | undefined,
  now = Date.now(),
): PresenceFreshness {
  return presenceFreshness({ updatedAt, now })
}

const DEVICE_STATUS_LABEL: Record<string, string> = {
  online: 'Online',
  idle: 'Ausente',
  dnd: 'Ocupado',
  invisible: 'Invisível',
  offline: 'Offline',
}

export function devicePresenceStatusLabel(status: PresenceStatus | string): string {
  return DEVICE_STATUS_LABEL[status] ?? 'Offline'
}

/** Idade curta para a lista de aparelhos; não substitui o estado do core. */
export function presenceAgeLabel(updatedAt: number | undefined, now = Date.now()): string {
  if (!updatedAt || updatedAt <= 0) return 'sem sessão'
  const age = Math.max(0, now - updatedAt)
  if (age < 5_000) return 'agora'
  if (age < 60_000) return `há ${Math.floor(age / 1_000)} s`
  if (age < 3_600_000) return `há ${Math.floor(age / 60_000)} min`
  return `há ${Math.floor(age / 3_600_000)} h`
}
