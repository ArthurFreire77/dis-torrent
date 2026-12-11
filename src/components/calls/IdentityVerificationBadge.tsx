import { useEffect, useState } from 'react'
import { services } from '../../services'
import { identityVerificationState, type IdentityVerificationState } from '../../services/identityVerification'
import { Icon, Icons } from '../../shared/icons'

export function IdentityVerificationBadge({ fp }: { fp: string }) {
  const [state, setState] = useState<IdentityVerificationState>('unverified')
  useEffect(() => {
    let alive = true
    Promise.all([services.identityGet(), services.safetyNumber(fp)])
      .then(([identity, code]) => {
        if (alive && identity) setState(identityVerificationState(fp, code, identity.fingerprint))
      })
      .catch(() => { if (alive) setState('unverified') })
    return () => { alive = false }
  }, [fp])
  const verified = state === 'verified'
  const changed = state === 'changed'
  const label = verified ? 'Identidade verificada por safety number' : changed ? 'O código de identidade mudou — verifique novamente' : 'Identidade ainda não verificada'
  return (
    <span aria-label={label} title={label} style={{ display: 'inline-flex', color: verified ? '#57f287' : changed ? '#ff9c9c' : '#949ba4', flexShrink: 0 }}>
      <Icon d={verified ? Icons.check : Icons.shield} size={11} />
    </span>
  )
}
