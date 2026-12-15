// Show the notes once after upgrading an existing profile, never on a downgrade.
export function isUpgrade(previous: string | null, current: string) {
  const parse = (v: string) =>
    /^(0|[1-9]\d*)(\.(0|[1-9]\d*)){2}$/.test(v) ? v.split(".").map(Number) : null
  const old = parse(previous ?? "")
  const next = parse(current)
  if (!old || !next || [...old, ...next].some((n) => n > 0xffffffff)) return false
  for (let i = 0; i < 3; i++) {
    if (old[i] !== next[i]) return next[i] > old[i]
  }
  return false
}

export type ReleaseNote = {
  version: string
  fr: string[]
  en: string[]
  topic?: string
  priority?: number
}

// Only the first line supplied for each release is a highlight. Keep full
// notes in history. Newer instructions supersede older ones on the same topic.
export function highlights(
  notes: readonly ReleaseNote[],
  previous: string | null,
  current: string,
  language: "fr" | "en",
) {
  const since = isUpgrade(previous, current) ? previous : null
  const range = notes
    .filter((note) =>
      note.version === current ||
      (since && isUpgrade(since, note.version) && isUpgrade(note.version, current)),
    )
    .sort((a, b) => a.version === b.version ? 0 : isUpgrade(a.version, b.version) ? 1 : -1)
  const topics = new Set<string>()
  const distinct = range.filter(({ topic, version }) => {
    const key = topic ?? version
    if (topics.has(key)) return false
    topics.add(key)
    return true
  })
  // One release can have multiple changes. For a jump, give each release
  // one slot and prefer significant changes over minor fixes.
  const lines = range.length === 1
    ? range[0][language]
    : distinct
        .sort((a, b) => (b.priority ?? 1) - (a.priority ?? 1))
        .map((note) => note[language][0])
  const result: string[] = []
  let remaining = 220
  for (const line of lines) {
    if (!line || result.includes(line) || line.length > remaining) continue
    result.push(line)
    remaining -= line.length
    if (result.length === 3) break
  }
  return result
}
