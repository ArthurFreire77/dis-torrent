export function callEventTargetsMe(
  ev: { target_fp?: unknown },
  myFp: string,
): boolean {
  const target = typeof ev.target_fp === 'string' ? ev.target_fp.trim() : ''
  if (!target) return true
  return !!myFp && target === myFp
}
