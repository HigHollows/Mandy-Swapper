// Les textes français servent de clés. Ajouter une langue = ajouter un dictionnaire ci-dessous.
import en from "./en";

const DICTS: Record<string, Record<string, string>> = { en };
let lang = "fr";
export const setLocale = (l: string | undefined) => { lang = l || "fr"; document.documentElement.lang = lang; };
export const locale = () => lang;
export const t = (s: string) => DICTS[lang]?.[s] ?? s;
