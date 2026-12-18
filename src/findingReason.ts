import { isSharedValue, isSystem } from "./findingSelection"
import { findingCaption, overlapsExclusion, type Finding } from "./model"
import type { Translator } from "./i18n"

export function keptLabel(
  count: number,
  { t, number }: { t: Translator; number: (n: number) => string },
) {
  return (
    number(count) +
    " " +
    (count === 1 ? t("élément conservé", "item kept") : t("éléments conservés", "items kept"))
  )
}

const specificReasons = new Set([
  "Application modifiée · actualisez la liste",
  "Application protégée",
  "Association partagée",
  "Cache de l’installeur non vérifié",
  "Cible différente",
  "Raccourci commun aux comptes Windows",
  "Désinstalleur encore présent",
  "Dossier McAfee à conserver",
  "Données personnelles possibles",
  "Programme de plus de 512 Mio",
])

// Presentation only. Never infer eligibility or permission from translated notes.
export function lockedReason(
  item: Finding,
  { preview, nameOnly, ignored }: { preview?: boolean; nameOnly?: boolean; ignored: string[] },
  { t, term }: { t: Translator; term: (text: string) => string },
) {
  if (
    (item.note === "Désinstalleur partagé avec un autre programme Blizzard" ||
      item.note === "Service de mise à jour de Battle.net") &&
    !item.partial &&
    !overlapsExclusion(item.path, ignored)
  )
    return term(item.note)
  if (preview) return t("Désinstallation non confirmée", "Removal not confirmed")
  if (isSystem(item))
    return t(
      "Plume ne modifie pas ces composants de Windows.",
      "Plume leaves these Windows components in place.",
    )
  if (overlapsExclusion(item.path, ignored)) return t("Exclu", "Excluded")
  if (item.partial)
    return t(
      "Plume n’a pas pu vérifier cet élément en entier.",
      "Plume could not check this entire item.",
    )
  const caption = findingCaption(item)
  if (caption === "Contenu impossible à vérifier")
    return t("Plume n’a pas pu vérifier le contenu.", "Plume could not verify the contents.")
  if (caption === "Référence retirée")
    return t("Plume n’a plus les éléments nécessaires pour vérifier ce cache.", "Plume no longer has the information needed to verify this cache.")
  if (caption === "Réglage retiré")
    return t("Le réglage qui identifiait ce dossier a été retiré.", "The setting that identified this folder was removed.")
  if (caption === "Nom du produit" && item.category === "Emplacement")
    return t("Plume ne peut pas confirmer que tout le dossier appartient à cette appli.", "Plume can’t confirm the whole folder belongs to this app.")
  if (caption === "Propriétaire de la clé non confirmé")
    return t(
      "Plume ne peut pas vérifier à quelle application appartient ce réglage.",
      "Plume can’t verify which app owns this setting.",
    )
  if (caption === "Autre application inscrite" || caption === "Installation partagée")
    return t("Peut être utilisé par une autre appli", "May be used by another app")
  if (caption === "Dossier partagé Autodesk")
    return t("Dossier partagé entre plusieurs produits Autodesk", "Shared by Autodesk products")
  if (caption === "Présent avant l’installation")
    return t("Déjà présent avant l’installation", "Already present before installation")
  if (caption === "Nom proche")
    return t(
      "Le nom est proche, mais le lien avec l’application est incertain.",
      "A similar name alone does not identify the app.",
    )
  if (caption === "Nom dérivé ou données partagées")
    return t(
      "Ce dossier peut servir à d’autres applications.",
      "Other apps may use this folder.",
    )
  if (caption === "Cible non vérifiée")
    return t(
      "Plume ne sait pas quel programme ouvre ce raccourci.",
      "Plume can’t tell which app this shortcut opens.",
    )
  if (caption === "Cible liée à l’application")
    return t(
      "La cible seule ne suffit pas à vérifier ce raccourci.",
      "The target alone can’t verify this shortcut.",
    )
  if (caption === "Raccourci de même nom")
    return t(
      "Le nom seul ne suffit pas à vérifier ce raccourci.",
      "The name alone can’t verify this shortcut.",
    )
  if (caption === "Éditeur et produit identifiés" && item.category === "Valeur de registre")
    return t(
      "Le nom du produit ne confirme pas à qui appartient ce réglage.",
      "The product name alone cannot identify who owns this setting.",
    )
  if (specificReasons.has(caption)) return term(caption)
  if (isSharedValue(item))
    return t("Réglage partagé avec d’autres applications", "Setting shared with other apps")
  if (nameOnly || caption === "Nom seul")
    return t(
      "Le nom seul ne suffit pas à identifier l’application.",
      "A name alone cannot identify the app.",
    )
  if (caption === "Emplacement distinct")
    return t("Hors du dossier choisi", "Outside the selected folder")
  if (item.category === "Registre" && item.path.startsWith("HKLM\\"))
    return t(
      "Plume ne peut pas sauvegarder ce réglage Windows. Il reste en place.",
      "Plume can’t back up this Windows setting. It will stay in place.",
    )
  if (item.category === "Registre")
    return t(
      "Plume ne peut pas garantir la restauration de cette clé.",
      "Plume can’t guarantee this key can be restored.",
    )
  if (item.category === "Programme local")
    return t(
      "Le dossier du programme n’a pas pu être vérifié.",
      "The program folder could not be verified.",
    )
  if (caption === "Dossier temporaire · nom exact")
    return t(
      "Le nom de ce dossier temporaire ne suffit pas à identifier son propriétaire.",
      "The temporary folder name alone does not identify its owner.",
    )
  if (item.category === "Installation" || item.category === "Emplacement")
    return t(
      "Plume ne peut pas vérifier tout le contenu du dossier.",
      "Plume can’t verify everything in this folder.",
    )
  return t(
    "Le lien avec l’application est incertain.",
    "It’s unclear which app owns this item.",
  )
}
