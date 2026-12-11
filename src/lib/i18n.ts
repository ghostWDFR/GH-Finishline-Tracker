/**
 * The language of the interface.
 *
 * English is the source: the English text in the code is the key of its translation, and the
 * dictionaries are in `src/locales/`. The keys are typed, so `pnpm typecheck` reports a text that
 * has no translation (`ru.ts` defines the keys) and a dictionary that misses one.
 *
 * A language is applied at once: `App` subscribes to the setting and draws everything again. For
 * that reason a text must be translated while a component renders, never when a module is loaded;
 * constants with texts use `lazy`.
 *
 * What stays English: names of statuses, fields and files inside the workspace, and everything an
 * agent reads (MCP tools, the command line, the rules written into a workspace).
 */
import { Fragment, createElement, type ReactNode } from "react";
import { ru, type Dictionary, type PluralKey, type TextKey } from "../locales/ru";
import { de } from "../locales/de";
import { fr } from "../locales/fr";
import { es } from "../locales/es";

export type { PluralKey, TextKey };

/** `label` is the name of the language in that language: it must be found by someone who cannot read the current one. */
export const LANGUAGES = [
  { id: "en", label: "English", locale: "en-US" },
  { id: "ru", label: "Русский", locale: "ru-RU" },
  { id: "de", label: "Deutsch", locale: "de-DE" },
  { id: "fr", label: "Français", locale: "fr-FR" },
  { id: "es", label: "Español", locale: "es-ES" },
] as const;

export type Language = (typeof LANGUAGES)[number]["id"];

const DICTIONARIES: Record<Language, Dictionary | null> = { en: null, ru, de, fr, es };

let dictionary: Dictionary | null = null;
let pluralRules = new Intl.PluralRules("en-US");

/** Locale of dates, numbers and money: always the language of the interface, not of the system. */
export let LOCALE: string = "en-US";

/** Reads a stored language id. An unknown value falls back to English. */
export function findLanguage(id?: string | null): (typeof LANGUAGES)[number] {
  return LANGUAGES.find((l) => l.id === id) ?? LANGUAGES[0];
}

export function applyLanguage(id?: string | null): void {
  const language = findLanguage(id);
  dictionary = DICTIONARIES[language.id];
  LOCALE = language.locale;
  pluralRules = new Intl.PluralRules(LOCALE);
  document.documentElement.lang = language.id;
}

type Vars = Record<string, string | number>;

/** One English word can need two translations: the part after `##` tells them apart and is never shown. */
const source = (key: string) => key.split("##")[0];
const lookup = (key: string) => dictionary?.texts[key as TextKey] ?? source(key);

/** The text in the current language; `{name}` is replaced by `vars.name`. */
export function tr(key: TextKey, vars?: Vars): string {
  const text = lookup(key);
  return vars ? text.replace(/\{(\w+)\}/g, (all, name) => (name in vars ? String(vars[name]) : all)) : text;
}

/** Like `tr`, for a sentence with elements inside: `tx("Press {key} to open", { key: <Kbd>K</Kbd> })`. */
export function tx(key: TextKey, vars: Record<string, ReactNode>): ReactNode {
  const parts = lookup(key).split(/\{(\w+)\}/);
  return createElement(Fragment, null, ...parts.map((part, i) => (i % 2 ? vars[part] : part)));
}

/** With a capital first letter: many languages write months, days and counts in small letters even where a heading starts. */
export const capital = (text: string): string => text.charAt(0).toLocaleUpperCase(LOCALE) + text.slice(1);

/** The form of a noun for a count, without the number: `noun(3, "task")` is "tasks". */
export function noun(n: number, one: PluralKey, many: string = one + "s"): string {
  const forms = dictionary?.plurals[one];
  if (!forms) return n === 1 ? one : many;
  const rule = pluralRules.select(n);
  // Two forms (one, other) or, in Russian, three (one, few, many).
  return rule === "one" ? forms[0] : forms.length === 3 && rule === "few" ? forms[1] : forms[forms.length - 1];
}

/** A count with its noun: `plural(3, "task")` is "3 tasks". */
export const plural = (n: number, one: PluralKey, many?: string): string => `${n} ${noun(n, one, many)}`;

/**
 * A constant with texts, translated each time a text is read. `T` keeps the texts typed as keys:
 * `const label = lazy({ todo: "To do" })`.
 */
export function lazy<const T extends Record<string, TextKey>>(texts: T): { readonly [K in keyof T]: string } {
  const out = {};
  for (const key of Object.keys(texts)) {
    Object.defineProperty(out, key, { enumerable: true, get: () => tr(texts[key]) });
  }
  return out as { readonly [K in keyof T]: string };
}
