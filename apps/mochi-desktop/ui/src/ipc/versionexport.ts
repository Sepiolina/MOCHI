// Typed wrapper over Export as ZIP or tar (owner request 2026-12-10). The export itself is the
// job kind `export_version` (`startJob`). Types come from Rust through ts-rs.
import { invoke } from "@tauri-apps/api/core";

import { destinationDialog } from "./dialogs";
import type { ArchiveFormat } from "./generated/ArchiveFormat";
import type { ExportTargetView } from "./generated/ExportTargetView";

export type { ExportTargetView };

/**
 * The native save dialog for the new file, shown by Rust: it suggests the archive's own name with
 * the format's extension. Rust keeps the answer for the export job; `null` if cancelled.
 */
export function chooseVersionExport(handle: number, format: ArchiveFormat): Promise<ExportTargetView | null> {
  return invoke<ExportTargetView | null>("choose_version_export", {
    handle,
    format,
    text: destinationDialog(format),
  });
}
