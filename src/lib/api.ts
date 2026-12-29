import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppError } from "./types";

export const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export class CallError extends Error {
  kind: string;
  constructor(error: AppError | string) {
    const normalized: AppError =
      typeof error === "string" ? { kind: "internal", message: error } : error;
    super(normalized.message);
    this.kind = normalized.kind;
  }
}

/** Typed wrapper around Tauri's invoke with consistent error objects. */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new CallError({
      kind: "internal",
      message:
        "This is the browser preview. NovaMind's local engine is only available in the desktop app.",
    });
  }
  try {
    return await invoke<T>(command, args);
  } catch (raw) {
    if (raw && typeof raw === "object" && "message" in raw) {
      throw new CallError(raw as AppError);
    }
    throw new CallError({ kind: "internal", message: String(raw) });
  }
}

export function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => undefined);
  return listen<T>(event, (message) => handler(message.payload));
}

export const errorMessage = (error: unknown): string => {
  if (error instanceof CallError) return error.message;
  if (error instanceof Error) return error.message;
  return String(error);
};

/** Native dialogs (Tauri plugin). Falls back to no-op in a browser. */
export async function pickFiles(): Promise<string[]> {
  if (!isTauri()) return [];
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    multiple: true,
    directory: false,
    filters: [
      {
        name: "Documents",
        extensions: ["txt", "md", "markdown", "pdf", "docx", "csv", "tsv", "json", "html", "rtf", "log", "yml", "yaml", "png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp"],
      },
    ],
  });
  if (!selected) return [];
  return Array.isArray(selected) ? selected : [selected];
}

export async function pickFolder(): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({ directory: true, multiple: false });
  return typeof selected === "string" ? selected : null;
}

export async function pickSavePath(
  defaultPath: string,
  filters?: { name: string; extensions: string[] }[],
): Promise<string | null> {
  if (!isTauri()) return null;
  const { save } = await import("@tauri-apps/plugin-dialog");
  const selected = await save({ defaultPath, filters });
  return selected ?? null;
}
