// Typed wrappers over the preview commands (src-tauri/src/preview.rs): look at one file of an
// open archive without extracting it. Rust reads the file into memory, checks it, decides from
// its content what it is, and returns text or an image's bytes; no path crosses.
import { invoke } from "@tauri-apps/api/core";

import type { PreviewView } from "./generated/PreviewView";

export type { PreviewView };

/** The file `key` of snapshot `seq` of an open MOCHI archive. */
export function previewEntry(handle: number, seq: number, key: string): Promise<PreviewView> {
  return invoke<PreviewView>("preview_entry", { handle, seq, key });
}

/** The same for an open foreign archive (ZIP, 7z, RAR, tar). */
export function previewForeignEntry(handle: number, key: string): Promise<PreviewView> {
  return invoke<PreviewView>("preview_foreign_entry", { handle, key });
}

/** The preview was closed: stop reading for it. */
export function cancelPreview(): Promise<null> {
  return invoke<null>("cancel_preview");
}
