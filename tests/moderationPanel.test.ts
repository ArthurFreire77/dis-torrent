import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

test('expulsar remove o membro sem transformar a ação em banimento', () => {
  const source = readFileSync('src/components/social/socialModeration.tsx', 'utf8')
  const start = source.indexOf("if (kind === 'kick')")
  const end = source.indexOf("} else if (kind === 'ban')", start)
  assert.ok(start >= 0 && end > start)
  const kick = source.slice(start, end)
  assert.match(kick, /services\.memberKick\(communityId, target\)/)
  assert.doesNotMatch(kick, /services\.(?:moderate|ban)\(/)
})
