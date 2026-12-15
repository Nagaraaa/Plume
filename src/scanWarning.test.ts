import { expect, it } from "vitest"
import { locales } from "./i18n"
import { scanWarning } from "./scanWarning"

it("keeps a completed scan quiet, with or without results", () => {
  expect(scanWarning([], [], locales.fr)).toBe("")
  expect(scanWarning([], [{ category: "Dossier", partial: false }], locales.en)).toBe("")
})

it("identifies an incomplete source even with zero findings", () => {
  expect(scanWarning(["Tâches planifiées"], [], locales.fr)).toContain("toutes les tâches planifiées")
  expect(scanWarning(["Tâches planifiées"], [], locales.en)).toContain("all scheduled tasks")
  expect(scanWarning(["Services et pilotes"], [], locales.en)).toContain("services and drivers")
})

it("keeps the warning if only the row reports a partial result", () => {
  for (const [category, label] of [
    ["Dossier", "folders"],
    ["Valeur de registre", "compatibility"],
    ["Référence système", "System references"],
  ]) {
    expect(scanWarning([], [{ category, partial: true }], locales.en)).toContain(label)
  }
})

it("lists simultaneous limitations once each, without calling a task a folder", () => {
  expect(scanWarning(
    ["Tâches planifiées", "Services et pilotes", "Tâches planifiées"],
    [{ category: "Référence système", partial: true }, { category: "Dossier", partial: true }],
    locales.en,
  )).toBe("Incomplete check · Scheduled tasks · Services and drivers · Folders")
})
