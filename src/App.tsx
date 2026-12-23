import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Activity, Archive, BarChart3, Boxes, Bug, ClipboardCheck, CodeXml, Database, Download, LayoutGrid, Layers, Search, Settings as Cog, Wrench, Gauge } from "lucide-react";
import { call, on } from "./lib/api";
import { setLocale, t } from "./lib/i18n";
import type { AppState, Report } from "./lib/types";
import { AppCtx, Btn, Modal, ReportView, type Ctx } from "./lib/ui";
import Library from "./pages/Library";
import Preparation from "./pages/Preparation";
import Mods from "./pages/Mods";
import Profiles from "./pages/Profiles";
import Saves from "./pages/Saves";
import Downloads from "./pages/Downloads";
import Performance from "./pages/Performance";
import Stats from "./pages/Stats";
import Tools from "./pages/Tools";
import Settings from "./pages/Settings";
import Onboarding from "./pages/Onboarding";
import BuildSheet from "./pages/BuildSheet";
import logo from "./assets/logo.png";

const Workshop = lazy(() => import("./pages/Workshop"));
const Debug = lazy(() => import("./pages/Debug"));
const Explorer = lazy(() => import("./pages/Explorer"));

const PAGES = [
  ["library", "Bibliothèque", LayoutGrid, Library], ["preparation", "Préparation", ClipboardCheck, Preparation],
  ["mods", "Mods", Boxes, Mods], ["profiles", "Profils", Layers, Profiles], ["saves", "Sauvegardes", Archive, Saves],
  ["downloads", "Téléchargements", Download, Downloads], ["stats", "Statistiques", BarChart3, Stats], ["perf", "Performances", Gauge, Performance],
  ["tools", "Outils", Wrench, Tools], ["workshop", "Atelier", CodeXml, Workshop], ["debug", "Débogage", Bug, Debug], ["explorer", "Données", Database, Explorer], ["settings", "Paramètres", Cog, Settings],
] as const;

type Ask = { title: string; body: ReactNode; action: string; disabled?: boolean; done: (ok: boolean) => void };

export default function App() {
  const [state, setState] = useState<AppState | null>(null);
  const [error, setError] = useState("");
  const [page, setPage] = useState<string>("library");
  const [sheet, setSheet] = useState<number | "new" | null>(null);
  const [toasts, setToasts] = useState<{ id: number; message: string; kind: string }[]>([]);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [search, setSearch] = useState<string | null>(null);
  const [wizard, setWizard] = useState(false);
  const stateRef = useRef<AppState | null>(null);

  const refresh = useCallback(async () => {
    try {
      const s = await call<AppState>("state");
      setLocale(s.settings.language);
      document.documentElement.dataset.theme = s.settings.theme || "mandy";
      stateRef.current = s;
      setState(s);
    } catch (e) { setError(String(e)); }
  }, []);

  const toast = useCallback((message: string, kind: "ok" | "error" = "ok") => {
    if (kind === "ok" && stateRef.current?.settings.notifications === "0") return;
    const id = Date.now() + Math.random();
    setToasts((v) => [...v, { id, message, kind }]);
    setTimeout(() => setToasts((v) => v.filter((x) => x.id !== id)), kind === "error" ? 9000 : 3500);
  }, []);

  const api = useMemo(() => {
    const run: Ctx["run"] = async (action, success) => {
      try {
        const r = await action();
        if (success) toast(success);
        return r;
      } catch (e) {
        toast(String(e), "error");
      } finally {
        await refresh();
      }
    };
    const confirm: Ctx["confirm"] = (title, body, action = t("Confirmer")) => new Promise((done) => setAsk({ title, body, action, done }));
    const preview: Ctx["preview"] = async (title, cmd, args, success) => {
      let report: Report;
      try { report = await call<Report>(cmd, { ...args, dry: true }); }
      catch (e) { toast(String(e), "error"); return false; }
      const simulate = stateRef.current?.settings.dry_run === "1";
      const ok = await new Promise<boolean>((done) => setAsk({
        title, done, action: simulate ? t("Mode simulation actif") : t("Appliquer"), disabled: simulate, body: <ReportView report={report} />,
      }));
      if (!ok) return false;
      return (await run(async () => { await call(cmd, { ...args, dry: false }); return true; }, success)) === true;
    };
    const play: Ctx["play"] = async (buildId, profileId) => {
      type L = { needs_confirm: boolean; exe: string; hash: string; args: string[] };
      const args = { buildId, profileId: profileId ?? null };
      let r = await run(() => call<L>("launch", { ...args, confirmHash: null }));
      if (r?.needs_confirm) {
        const ok = await confirm(t("Premier lancement de cet exécutable"), (
          <div className="selectable space-y-2 break-all">
            <p>{t("Vérifiez que ce programme est bien celui que vous attendez.")}</p>
            <p className="text-xs">{r.exe}</p>
            <p className="text-xs text-dim">SHA-256 : {r.hash}</p>
            {r.args.length > 0 && <p className="text-xs">{t("Arguments")} : {r.args.join(" ")}</p>}
          </div>
        ), t("Lancer"));
        if (!ok) return;
        const hash = r.hash;
        r = await run(() => call<L>("launch", { ...args, confirmHash: hash }));
      }
      if (r && !r.needs_confirm) toast(t("Lanceur démarré. Le temps de jeu compte dès que le moteur tourne."));
    };
    return { refresh, run, toast, confirm, preview, play, go: setPage, openBuild: setSheet };
  }, [refresh, toast]);

  useEffect(() => {
    void refresh();
    const stops = [on("changed", () => void refresh())];
    const timer = setInterval(() => void refresh(), 15000);
    return () => { clearInterval(timer); stops.forEach((s) => s.then((f) => f())); };
  }, [refresh]);

  useEffect(() => {
    if (!state || state.settings.update_check === "0") return;
    call<{ version: string | null }>("check_update")
      .then((u) => u?.version && toast(`${t("Mise à jour disponible")} : ${u.version} — ${t("voir Paramètres")}`))
      .catch(() => {}); // hors ligne ou aucune version publiée : silencieux au démarrage
  }, [!!state]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (state && !state.settings.onboarded && state.builds.length === 0) setWizard(true);
  }, [!!state]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!e.ctrlKey) return;
      if (e.key.toLowerCase() === "k") { e.preventDefault(); setSearch(""); }
      const p = PAGES[Number(e.key) - 1];
      if (p) { e.preventDefault(); setPage(p[0]); }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  if (!state) return <div className="flex h-full items-center justify-center p-8 text-dim">{error || "Mandy Swapper…"}</div>;

  const Page = PAGES.find((p) => p[0] === page)![3];
  const badges: Record<string, number> = {
    mods: state.conflicts.length, downloads: state.downloads.filter((d) => ["running", "queued", "scanning"].includes(d.status)).length,
  };
  const close = (ok: boolean) => { ask?.done(ok); setAsk(null); };

  return (
    <AppCtx.Provider value={{ state, ...api }}>
      <div className="flex h-full">
        <nav className="flex w-60 shrink-0 flex-col border-r border-line bg-side px-3 py-5">
          <div className="mb-6 flex flex-col items-center">
            <img src={logo} alt="Mandy" className="w-40" />
            <div className="-mt-0.5 text-[10px] font-medium tracking-[0.55em] text-dim">SWAPPER</div>
          </div>
          <button onClick={() => setSearch("")} className="mb-4 flex h-9 items-center gap-2 rounded-lg border border-line bg-bg px-3 text-left text-[13px] text-dim transition-colors hover:border-dim/50 hover:text-ink">
            <Search size={14} /><span className="flex-1">{t("Rechercher")}</span><kbd className="text-[10px]">Ctrl K</kbd>
          </button>
          {PAGES.map(([id, label, Icon], i) => (
            <button key={id} onClick={() => setPage(id)} title={i < 9 ? `${t(label)} (Ctrl ${i + 1})` : t(label)} aria-current={page === id}
              className={`relative mb-0.5 flex h-10 items-center gap-3 rounded-lg px-3 transition-colors ${page === id ? "bg-raised text-ink" : "text-dim hover:bg-panel hover:text-ink"}`}>
              {page === id && <span className="absolute -left-3 h-5 w-0.5 rounded-r bg-accent" />}
              <Icon size={17} strokeWidth={1.75} className={page === id ? "text-accent" : ""} />
              <span className="flex-1 text-left">{t(label)}</span>
              {!!badges[id] && <span className="rounded-md border border-line bg-bg px-1.5 text-[11px] text-ink">{badges[id]}</span>}
            </button>
          ))}
          <div className="mt-auto flex items-center gap-2 border-t border-line px-2 pt-4 text-xs text-dim">
            <Activity size={14} className={state.running.length ? "text-ok" : ""} />
            {state.running.length ? `${t("En jeu")} : ${state.builds.filter((b) => state.running.includes(b.id)).map((b) => b.name).join(", ")}` : t("Aucun jeu en cours")}
          </div>
        </nav>
        <main className="min-w-0 flex-1 overflow-auto px-8 py-7">
          {state.notices.map((n) => <p key={n} className="mb-4 rounded-lg border border-line border-l-2 border-l-warn bg-panel px-3 py-2 text-[13px]">{n}</p>)}
          <div key={page} className="rise mx-auto max-w-6xl"><Suspense fallback={null}><Page /></Suspense></div>
        </main>
      </div>

      {sheet !== null && <BuildSheet id={sheet} onClose={() => setSheet(null)} />}
      {wizard && <Onboarding onClose={() => setWizard(false)} />}
      {search !== null && <SearchPalette query={search} setQuery={setSearch} state={state} go={setPage} openBuild={setSheet} />}
      {ask && (
        <Modal title={ask.title} onClose={() => close(false)} wide footer={<>
          <Btn onClick={() => close(false)}>{t("Annuler")}</Btn>
          <Btn variant="primary" disabled={ask.disabled} onClick={() => close(true)}>{ask.action}</Btn>
        </>}>{ask.body}</Modal>
      )}
      <div className="fixed bottom-4 right-4 z-50 flex w-96 flex-col gap-2" role="status">
        {toasts.map((x) => <div key={x.id} className={`rise selectable rounded-xl border bg-raised px-4 py-3 shadow-xl ${x.kind === "error" ? "border-danger/60" : "border-line"}`}>{x.message}</div>)}
      </div>
    </AppCtx.Provider>
  );
}

function SearchPalette({ query, setQuery, state, go, openBuild }: { query: string; setQuery: (q: string | null) => void; state: AppState; go: (p: string) => void; openBuild: (id: number) => void }) {
  const q = query.toLowerCase();
  const items = [
    ...PAGES.map((p) => ({ label: t(p[1]), kind: "Page", act: () => go(p[0]) })),
    ...state.builds.map((b) => ({ label: b.name, kind: "Build", act: () => openBuild(b.id) })),
    ...state.mods.map((m) => ({ label: m.name, kind: "Mod", act: () => go("mods") })),
    ...state.profiles.map((p) => ({ label: p.name, kind: t("Profil"), act: () => go("profiles") })),
    ...state.saves.map((s) => ({ label: s.name, kind: t("Sauvegarde"), act: () => go("saves") })),
  ].filter((i) => i.label.toLowerCase().includes(q)).slice(0, 12);
  const pick = (i: (typeof items)[number]) => { setQuery(null); i.act(); };
  return (
    <Modal title={t("Rechercher")} onClose={() => setQuery(null)}>
      <input autoFocus className="input mb-3" value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Enter" && items[0] && pick(items[0])} />
      {items.map((i, n) => (
        <button key={n} onClick={() => pick(i)} className="flex w-full justify-between rounded-lg px-3 py-2 text-left hover:bg-raised"><span>{i.label}</span><span className="text-xs text-dim">{i.kind}</span></button>
      ))}
    </Modal>
  );
}
