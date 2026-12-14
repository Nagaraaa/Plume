import { createContext, useContext } from "react"
import { displayDate, formatSize, type Language } from "./model"
import { translateTerm } from "./terms"

export type Translator = (fr: string, en: string) => string

// Keep native labels and identifiers unchanged until they are displayed.
function makeLocale(language: Language) {
  const t: Translator = (fr, en) => (language === "fr" ? fr : en)
  const formatter = new Intl.NumberFormat(t("fr-FR", "en-US"))
  return {
    language,
    t,
    term: (text: string) => (language === "fr" ? text : translateTerm(text)),
    size: (bytes: number) => formatSize(bytes, language),
    date: (value: string) => displayDate(value, language),
    number: (n: number) => formatter.format(n),
  }
}
export const locales = { fr: makeLocale("fr"), en: makeLocale("en") }
export const I18n = createContext(locales.fr)
export const useI18n = () => useContext(I18n)
