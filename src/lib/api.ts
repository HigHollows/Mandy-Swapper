import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";

type Backend = {
  invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  listen: <T>(event: string, cb: (payload: T) => void) => Promise<() => void>;
};

export const backend: Backend = {
  invoke: (cmd, args) => invoke(cmd, args),
  listen: (event, cb) => listen(event, (e) => cb(e.payload as never)),
};

export const call = <T = void>(cmd: string, args?: Record<string, unknown>) => backend.invoke<T>(cmd, args);
export const on = <T>(event: string, cb: (payload: T) => void) => backend.listen<T>(event, cb);

export const pickFolder = async (title?: string) => (await open({ directory: true, title })) as string | null;
export const pickFile = async (extensions: string[], title?: string) =>
  (await open({ title, filters: [{ name: extensions.join(", "), extensions }] })) as string | null;
export const pickSave = (defaultPath: string, ext: string) => save({ defaultPath, filters: [{ name: ext, extensions: [ext] }] });
export const IMAGES = ["png", "jpg", "jpeg", "webp"];
