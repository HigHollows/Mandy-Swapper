// Construit une version signée et prépare les fichiers à joindre à une release GitHub.
// Usage : node scripts/release.mjs "Notes de version"
// La clé privée reste hors du dépôt (par défaut ~/.tauri/mandy-swapper.key).
import { execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";

const { version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const key = process.env.MANDY_KEY ?? `${homedir()}/.tauri/mandy-swapper.key`;
if (!existsSync(key)) throw new Error(`Clé de signature introuvable : ${key}`);
// Les chemins de compilation (dossier du compte Windows) ne doivent pas figurer dans l'exécutable publié.
execSync("npx tauri build", {
  stdio: "inherit",
  env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: [`--remap-path-prefix=${process.cwd()}=mandy`, `--remap-path-prefix=${homedir()}=~`].reverse().join("\x1f"), TAURI_SIGNING_PRIVATE_KEY: readFileSync(key, "utf8").trim(), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "" },
});

const name = `Mandy Swapper_${version}_x64-setup.exe`;
const asset = `Mandy-Swapper_${version}_x64-setup.exe`; // GitHub remplace les espaces
const dir = "target/release/bundle/nsis";
rmSync("release", { recursive: true, force: true });
mkdirSync("release");
copyFileSync(`${dir}/${name}`, `release/${asset}`);
writeFileSync("release/latest.json", JSON.stringify({
  version,
  notes: process.argv[2] ?? "",
  pub_date: new Date().toISOString(),
  platforms: { "windows-x86_64": {
    signature: readFileSync(`${dir}/${name}.sig`, "utf8").trim(),
    url: `https://github.com/HigHollows/Mandy-Swapper/releases/download/v${version}/${asset}`,
  } },
}, null, 2));
console.log(`\nPrêt. Créez la release « v${version} » et joignez les deux fichiers du dossier release/ :\nhttps://github.com/HigHollows/Mandy-Swapper/releases/new?tag=v${version}`);
