// Liste les textes de l'interface absents du dictionnaire anglais : node scripts/i18n-keys.mjs
import { readFileSync, readdirSync } from "node:fs";
const files = ["src/App.tsx", "src/lib/ui.tsx", "src/lib/Updates.tsx", ...readdirSync("src/pages").map((f) => `src/pages/${f}`)];
const keys = new Set();
for (const f of files) for (const m of readFileSync(f, "utf8").matchAll(/\bt\("((?:[^"\\]|\\.)*)"\)|\b(?:field|folder|toggle)\("((?:[^"\\]|\\.)*)"/g)) keys.add(m[1] ?? m[2]);
let dict = "";
try { dict = readFileSync("src/lib/en.ts", "utf8"); } catch {}
const missing = [...keys].filter((k) => !dict.includes(JSON.stringify(k) + ":"));
console.log(missing.join("\n"));
console.error(`${missing.length} manquant(s) sur ${keys.size}`);
