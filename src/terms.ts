import translations from "./terms.json"

// Shared with the native report writer. Look up only labels supplied by Plume.
// Names, commands, paths and Windows diagnostics are data, even in an English UI.
const terms: Readonly<Record<string, string>> = translations
const partial = " · Analyse partielle"
const unverified = "Désinstallation non vérifiée. Actualisez la liste des applications."

function lookup(text: string): string | undefined {
  return Object.hasOwn(terms, text) ? terms[text] : undefined
}

function finding(text: string): string | undefined {
  const age = /^Fichier temporaire · au moins (\d+) jours?$/.exec(text)
  if (age) {
    const unit = terms[age[1] === "1" ? "jour" : "jours"]
    return (
      terms["Fichier temporaire"] +
      " · " +
      terms["au moins"] +
      " " +
      age[1] +
      " " +
      unit +
      " old"
    )
  }

  const count =
    /^(?:(Compatibilité Windows|Démarrage|Prochain démarrage|Chemin d’application) · )?(\d+) (référence|valeur)s?( · lecture seule)?$/.exec(
      text,
    )
  if (count) {
    const [, kind, n, noun, readOnly] = count
    return [
      kind && terms[kind],
      n + " " + terms[noun + (n === "1" ? "" : "s")],
      readOnly && terms["lecture seule"],
    ]
      .filter(Boolean)
      .join(" · ")
  }

  // The shortened caption keeps only the profile, even in a partial scan.
  const close = " · fermez le navigateur"
  const profile = text.endsWith(close) ? text.slice(0, -close.length) : text
  if (
    /^(?:(?:Chrome|Edge|Brave|Vivaldi|Chromium)(?: · [^·\\/\r\n]+)?|Firefox|Opera(?: GX)? Stable)$/.test(
      profile,
    )
  ) {
    return profile === text ? profile : profile + " · " + terms["fermez le navigateur"]
  }
}

function diagnostic(text: string): string | undefined {
  if (text.startsWith(unverified + " "))
    return terms[unverified] + text.slice(unverified.length)
  const exit = /^Le désinstalleur a renvoyé le code (-?\d+)\.$/.exec(text)
  if (exit) return "The uninstaller returned code " + exit[1] + "."
  const installer = /^Windows Installer · erreur (-?\d+)$/.exec(text)
  if (installer) return "Windows Installer · error " + installer[1]
  const move = /^Windows a refusé le déplacement \((-?\d+)\)\.$/.exec(text)
  if (move) return "Windows refused to move the item (" + move[1] + ")."
  const file = /^Choisissez un fichier \.(csv|txt|html) sur un lecteur local\.$/.exec(text)
  if (file) return "Choose a ." + file[1] + " file on a local drive."
}

export function translateTerm(text: string): string {
  const fixed = lookup(text)
  if (fixed !== undefined) return fixed

  const scan =
    /^(Analyse ciblée|Analyse approfondie|Retrait manuel) · (\d+) résultats?( · Partielle)?$/.exec(
      text,
    )
  if (scan) {
    const [, label, count, incomplete] = scan
    const mode =
      label === "Analyse ciblée"
        ? "Targeted scan"
        : label === "Analyse approfondie"
          ? "Deep scan"
          : "Manual removal"
    return (
      mode +
      " · " +
      count +
      (count === "1" ? " result" : " results") +
      (incomplete ? " · Partial" : "")
    )
  }

  const isPartial = text.endsWith(partial)
  const base = isPartial ? text.slice(0, -partial.length) : text
  const label = (isPartial ? lookup(base) : undefined) ?? finding(base)
  if (label !== undefined) return label + (isPartial ? " · " + terms["Analyse partielle"] : "")

  const message = diagnostic(text)
  if (message !== undefined) return message

  // Quarantine failures have the form "item name · error". A name may
  // itself contain the separator or be identical to one of Plume's labels.
  const boundary = text.lastIndexOf(" · ")
  if (boundary > 0 && text.endsWith(".") && !/[\\/\r\n]/.test(text)) {
    const error = text.slice(boundary + 3)
    const translated = lookup(error) ?? diagnostic(error)
    if (translated !== undefined) return text.slice(0, boundary + 3) + translated
  }
  return text
}
