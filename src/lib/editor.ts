import { json } from "@codemirror/lang-json";
import { javascript } from "@codemirror/lang-javascript";
import { xml } from "@codemirror/lang-xml";
import { StreamLanguage } from "@codemirror/language";
import { lua } from "@codemirror/legacy-modes/mode/lua";
import { properties } from "@codemirror/legacy-modes/mode/properties";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { yaml } from "@codemirror/legacy-modes/mode/yaml";

// Coloration selon l'extension, partagée par l'atelier et l'explorateur.
const LANGUAGES: Record<string, () => ReturnType<typeof json> | ReturnType<typeof StreamLanguage.define>> = {
  json: () => json(), js: () => javascript(), ts: () => javascript({ typescript: true }), xml: () => xml(), meta: () => xml(),
  lua: () => StreamLanguage.define(lua), luau: () => StreamLanguage.define(lua), ini: () => StreamLanguage.define(properties),
  cfg: () => StreamLanguage.define(properties), toml: () => StreamLanguage.define(toml), yaml: () => StreamLanguage.define(yaml), yml: () => StreamLanguage.define(yaml),
};
export const language = (path: string) => { const l = LANGUAGES[path.split(".").pop()!.toLowerCase()]; return l ? [l()] : []; };
