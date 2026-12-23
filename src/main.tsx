import { createRoot } from "react-dom/client";
import "./index.css";
import App from "./App";
import Overlay from "./pages/Overlay";

async function boot() {
  // Données de démonstration : uniquement en développement et hors de la fenêtre Tauri.
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) await (await import("./lib/demo")).install();
  createRoot(document.getElementById("root")!).render(window.location.hash === "#overlay" ? <Overlay /> : <App />);
}
void boot();
