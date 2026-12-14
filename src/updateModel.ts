// Show the notes once after upgrading an existing profile, never on a downgrade.
export function isUpgrade(previous: string | null, current: string) {
  const parse = (v: string) =>
    /^(0|[1-9]\d*)(\.(0|[1-9]\d*)){2}$/.test(v) ? v.split(".").map(Number) : null
  const old = parse(previous ?? "")
  const next = parse(current)
  if (!old || !next) return false
  for (let i = 0; i < 3; i++) {
    if (old[i] !== next[i]) return next[i] > old[i]
  }
  return false
}
