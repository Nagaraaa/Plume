import { expect, it } from "vitest"
import {
  findingCaption,
  labels,
  scanLabels,
  searchFields,
  statusLabels,
  uninstallNotes,
  vanguardNote,
} from "./model"
import { translateTerm as en } from "./terms"

it("distinguishes the reader's settings from its cache in both result views", () => {
  for (const [label, expected] of [
    ["Cache de miniatures", "Thumbnail cache"],
    ["Cache de l’application", "App cache"],
    ["Cache local vérifié", "Verified local cache"],
    ["Dossier de l’application · autorisation Windows", "App folder · Windows permission required"],
    ["Préférences de l’application", "App preferences"],
    ["Données personnelles possibles", "May contain personal data"],
    ["Dossier d’installation vérifié", "Verified installation folder"],
  ]) {
    expect(en(label)).toBe(expected)
    expect(en(findingCaption({ category: "Dossier", note: label, partial: false }))).toBe(expected)
  }
})

it("translates machine data retention and recovery without suggesting manual removal", () => {
  expect(en("Dossier modifié ou indisponible.")).toBe("The folder changed or is unavailable.")
  expect(en("Windows a refusé la modification. Le dossier reste en place.")).toBe(
    "Windows denied the change. The folder is unchanged.",
  )
  expect(en("Restaurez d’abord la clé de l’application.")).toBe("Restore the app key first.")
  expect(en("Propriétaire de la clé non confirmé")).toBe("Unconfirmed key owner")
})

it("keeps the name on a user registry backup failure", () => {
  expect(en("Opale Atlas · Sauvegarde impossible. La clé reste en place.")).toBe(
    "Opale Atlas · Backup failed. The key is unchanged.",
  )
})

it("translates completed scan logs without changing app names", () => {
  expect(en("Analyse ciblée · 0 résultat")).toBe("Targeted scan · 0 results")
  expect(en("Analyse approfondie · 1 résultat")).toBe("Deep scan · 1 result")
  expect(en("Retrait manuel · 12 résultats · Partielle")).toBe(
    "Manual removal · 12 results · Partial",
  )
  expect(en("Studio · 3 résultats")).toBe("Studio · 3 résultats")
})

it("couvre les colonnes, les recherches, les filtres et les portées", () => {
  expect(Object.values(labels).map(en)).toEqual([
    "Application",
    "Publisher",
    "Version",
    "Installation",
    "Size",
  ])
  expect(Object.values(scanLabels).map(en)).toEqual([
    "Browser caches",
    "Recent Office documents",
    "Recent Windows documents",
    "Manual search",
    "Temporary files",
  ])
  expect(Object.values(statusLabels).map(en)).toEqual([
    "All statuses",
    "Can be uninstalled",
    "Missing uninstaller",
    "Protected",
    "Shared folder",
  ])
  expect(Object.values(searchFields).map(en)).toEqual([
    "All fields",
    "Name",
    "Publisher",
    "Version",
    "Location",
    "Website",
    "Comment",
  ])
  expect(["PC", "Session · 32 bits", "Store"].map(en)).toEqual([
    "All users",
    "Current user · 32-bit",
    "Microsoft Store",
  ])
})

it("préserve le sens des entrées du journal et des avertissements", () => {
  expect(en("Désinstallation demandée")).toBe("Uninstall requested")
  expect(en("Entrée toujours présente")).toBe("Entry still present")
  expect(en("Redémarrage demandé")).toBe("Restart requested")
  expect(en("Retrait de la quarantaine")).toBe("Removed from quarantine")
  expect(en("Démarrage suspendu")).toBe("Startup disabled")
  expect(en("Réparation terminée. Redémarrage demandé.")).toBe(
    "Repair complete. Restart requested.",
  )
  expect(en("Aucun ajout à vérifier dans ce rapport.")).toContain("no additions")
  expect(en("Clé sauvegardée.")).toBe("Registry key backed up.")
  expect(en("Rapport enregistré.")).toBe("Report saved.")
})

it("traduit les notes et les légendes générées par le modèle, y compris les analyses partielles", () => {
  for (const [category, note, translated, caption] of [
    ["Registre", "0 valeur · lecture seule", "0 values · read-only", "0 values"],
    ["Registre", "1 valeur · lecture seule", "1 value · read-only", "1 value"],
    ["Registre", "9 valeurs · lecture seule", "9 values · read-only", "9 values"],
    [
      "Référence système",
      "2 références · lecture seule",
      "2 references · read-only",
      "2 references",
    ],
    [
      "Valeur de registre",
      "Démarrage · 1 référence · lecture seule",
      "Startup · 1 reference · read-only",
      "Startup · 1 reference",
    ],
    [
      "Valeur de registre",
      "Association de fichier · lecture seule",
      "File association · read-only",
      "File association",
    ],
    [
      "Programme local",
      "Retrait manuel · programme de la session",
      "Manual removal · current user’s program",
      "Local program",
    ],
    [
      "Cache web",
      "Chrome · Profile 3 · fermez le navigateur",
      "Chrome · Profile 3 · close the browser",
      "Chrome · Profile 3",
    ],
    [
      "Récents Windows",
      "Raccourci uniquement · document conservé",
      "Shortcut only · document kept",
      "",
    ],
  ]) {
    expect(en(note)).toBe(translated)
    expect(en(findingCaption({ category, note, partial: false }))).toBe(caption)
    expect(en(findingCaption({ category, note, partial: true }))).toBe(
      [caption, "Partial scan"].filter(Boolean).join(" · "),
    )
  }
  expect(en("Chrome · Dossier · fermez le navigateur")).toBe(
    "Chrome · Dossier · close the browser",
  )
  expect(en("Fichier temporaire · au moins 30 jours")).toBe(
    "Temporary file · at least 30 days old",
  )
  expect(en("Planificateur de tâches")).toBe("Task Scheduler")
  expect(en("Services et pilotes")).toBe("Services and drivers")
})

it("conserve les codes, les noms et le détail des erreurs Windows", () => {
  expect(en("Le désinstalleur a renvoyé le code 1603.")).toBe(
    "The uninstaller returned code 1603.",
  )
  expect(en("Windows Installer · erreur 1618")).toBe("Windows Installer · error 1618")
  expect(en("Choisissez un fichier .html sur un lecteur local.")).toBe(
    "Choose a .html file on a local drive.",
  )
  expect(en("Registre · Dossier · Windows a refusé le déplacement (5).")).toBe(
    "Registre · Dossier · Windows refused to move the item (5).",
  )
  expect(en("Démarrage · Clé protégée.")).toBe("Démarrage · Protected registry key.")
  const detail = "Accès refusé. (os error 5)"
  expect(
    en("Désinstallation non vérifiée. Actualisez la liste des applications. " + detail),
  ).toBe("Uninstall unverified. Refresh the application list. " + detail)
  for (const raw of [
    detail,
    "",
    "constructor",
    "__proto__",
    "toString",
    "Registre · Dossier",
    "Démarrage.exe",
    "Fichier temporaire · au moins dix jours",
    "Dossier · Accès refusé. (os error 5)",
    "C:\\Dossier\\Registre · Fichier inaccessible.",
    "HKCU\\Software\\Démarrage → Registre",
    "\\\\Serveur\\Registre · lecture seule",
    "C:\\Chrome · fermez le navigateur",
  ]) {
    expect(en(raw)).toBe(raw)
  }
})

const product = (name: string, publisher = "Riot Games") => ({
  id: name,
  name,
  publisher,
  kind: "EXE" as const,
})

it("traduit les guides reconnus sans modifier les noms des produits", () => {
  const apps = [
    product("Riot Vanguard"),
    product("Creative Cloud", "Adobe"),
    product("McAfee LiveSafe", "McAfee"),
    product("Norton 360", "Gen Digital"),
    product("AutoCAD 2025", "Autodesk"),
  ]
  const guides = uninstallNotes(apps, apps)
  expect(guides.map((guide) => en(guide.label))).toEqual([
    "Riot guide",
    "Adobe guide",
    "McAfee guide",
    "Norton guide",
    "Autodesk guide",
  ])
  for (const guide of guides) expect(en(guide.text)).not.toBe(guide.text)
  expect(en(guides[3].text)).toContain("won’t cancel your subscription")
})

it("traduit les avertissements des lanceurs et la conservation des préférences", () => {
  const apps = [
    product("EA app", "Electronic Arts"),
    product("Ubisoft Connect", "Ubisoft"),
    product("Adobe Photoshop 2025", "Adobe Inc."),
  ]
  const guides = uninstallNotes(apps, apps)
  expect(guides.map((guide) => en(guide.label))).toEqual(["Adobe guide", "EA guide", "Ubisoft guide"])
  expect(en(guides[0].text)).toContain("Keep")
  expect(en(guides[1].text)).toContain("won’t start")
  expect(en(guides[2].text)).toContain("local saves")
})

it("couvre les variantes du guide Riot selon les jeux encore installés", () => {
  const vg = product("Riot Vanguard")
  const a = product("VALORANT")
  const b = product("League of Legends")
  for (const remaining of [[], [a], [b], [a, b]]) {
    const names = remaining.map((game) => game.name).join(" and ")
    const withVanguard = en(vanguardNote([vg], [vg, ...remaining]))
    expect(withVanguard).toContain("After restarting")
    if (names) {
      expect(withVanguard).toContain(
        names + (remaining.length === 1 ? " requires" : " require"),
      )
    }
    const selected = { ...a, id: "another-install" }
    const gameOnly = en(vanguardNote([selected], [selected, ...remaining]))
    expect(gameOnly).toContain(names ? "Keep Vanguard for " + names : "another game needs it")
  }
})
