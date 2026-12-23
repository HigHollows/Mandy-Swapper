import { Car, Cpu, FileCode2, Gamepad2, Map, Package, Sparkles, User, Volume2, Crosshair, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { call } from "../lib/api";
import type { Mod } from "../lib/types";
import { useImage } from "../lib/ui";

export type Logo = { src: string; from: string };
const logos = new globalThis.Map<string, Logo | null>();

/** Logo trouvé par le moteur dans les fichiers du mod (gardé en mémoire pour la session). */
export function useLogo(m: Mod) {
  const key = `${m.id}:${m.files.map((f) => f.parked ?? f.rel).join("|")}`;
  const [logo, setLogo] = useState<Logo | null>(logos.get(key) ?? null);
  useEffect(() => {
    setLogo(logos.get(key) ?? null);
    if (!logos.has(key)) call<Logo | null>("mod_logo", { id: m.id }).then((l) => { logos.set(key, l ?? null); setLogo(l ?? null); }).catch(() => {});
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  return logo;
}

const ICONS: [RegExp, LucideIcon][] = [
  [/composant/i, Cpu], [/script/i, FileCode2], [/gameplay/i, Gamepad2], [/graph|visuel/i, Sparkles], [/son|audio|musi/i, Volume2],
  [/v[ée]hic|voiture/i, Car], [/perso|tenue|ped/i, User], [/carte|map|monde/i, Map], [/arme/i, Crosshair],
];
export const categoryIcon = (c: string) => ICONS.find(([r]) => r.test(c))?.[1] ?? Package;

/** Image choisie, sinon logo du mod, sinon icône de la catégorie. */
export function ModThumb({ mod, className = "" }: { mod: Mod; className?: string }) {
  const custom = useImage(mod.image);
  const logo = useLogo(mod);
  const Icon = categoryIcon(mod.category);
  return (
    <span className={`flex shrink-0 items-center justify-center overflow-hidden rounded-lg border border-line bg-raised ${className}`} aria-hidden>
      {custom ? <img src={custom} alt="" className="h-full w-full object-cover" />
        : logo ? <img src={logo.src} alt="" className="h-full w-full object-contain p-1" />
          : <Icon size={20} strokeWidth={1.5} className="text-dim" />}
    </span>
  );
}
