import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { FormEvent } from "react";

import { errorText } from "../browser/format";
import { ExtractChoices, onWindows } from "../extract/ExtractChoices";
import { previewText, useFolderPreview } from "../extract/folderPreview";
import { formatTime, t, tc } from "../i18n";
import type { ConflictChoice } from "../ipc/generated/ConflictChoice";
import type { ExtractPlan } from "../ipc/generated/ExtractPlan";
import {
  browseQuickExtract,
  closeQuick,
  planQuickExtract,
  previewQuickExtract,
  setQuickOpenFolder,
  startQuickExtract,
} from "../ipc/quick";
import type { QuickEvent } from "../ipc/quick";

/** What the form is about, from Rust. */
export type ExtractFormStart = Extract<QuickEvent, { event: "extract_prompt" }>;

/** What to do with files that are already in the folder, chosen before looking. */
type Existing = "ask" | "add_new" | "replace";

/**
 * The form of the shell's "Extract Files..." (`--extract-to`, owner request 2026-12-23), in the
 * compact window. The folder starts at the one the archive is in, every time. The rest is what
 * MOCHI can do: a new folder named after the archive, files that are already there kept, or
 * replaced with the old ones in the Recycle Bin / Trash, and a `.mochi` archive's older versions.
 * Extract looks first: files in the way are asked about here, not in a full window.
 */
export function ExtractForm({ start }: { start: ExtractFormStart }) {
  const versions = start.versions.filter((v) => v.expired !== true);
  const head = start.versions.at(-1)?.seq ?? 0;
  const [folder, setFolder] = useState(start.folder);
  const [newFolder, setNewFolder] = useState(true);
  const [existing, setExisting] = useState<Existing>("ask");
  const [seq, setSeq] = useState(head);
  const [openFolder, setOpenFolder] = useState(start.open_folder);
  const [plan, setPlan] = useState<ExtractPlan | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const folderRef = useRef<HTMLInputElement>(null);

  // The folder is ready to type over, and Enter accepts it.
  const asking = plan !== null;
  useEffect(() => {
    if (asking) return;
    folderRef.current?.focus();
    folderRef.current?.select();
  }, [asking]);

  const destination = useMemo(() => ({ folder, newFolder }), [folder, newFolder]);
  const look = useCallback((d: typeof destination) => previewQuickExtract(d.folder, d.newFolder), []);
  const preview = useFolderPreview(destination, look);
  const canExtract = !busy && preview?.state === "ready";

  const failed = (e: unknown) => {
    setBusy(false);
    setError(errorText(t("extract.toFailed"), e));
  };

  // Rust's own events take over the window once the extraction starts.
  const begin = (choice: ConflictChoice) => startQuickExtract(choice).then(() => undefined);

  const extract = (intoNew: boolean) => {
    setError(null);
    setBusy(true);
    planQuickExtract({ folder, new_folder: intoNew, seq })
      .then((p) => {
        const clear = p.existing_total === 0 && p.conflicts_total === 0;
        if (clear) return begin("add_new");
        if (p.conflicts_total === 0 && existing !== "ask") return begin(existing);
        setPlan(p);
        setBusy(false);
      })
      .catch(failed);
  };

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (canExtract) extract(newFolder);
  };

  const browse = () => {
    setError(null);
    browseQuickExtract(folder).then(
      (picked) => {
        if (picked !== null) setFolder(picked);
      },
      (e: unknown) => setError(errorText(t("extract.toBrowseFailed"), e)),
    );
  };

  const toggleOpenFolder = (open: boolean) => {
    setOpenFolder(open);
    setQuickOpenFolder(open).catch((e: unknown) => {
      setOpenFolder(!open);
      failed(e);
    });
  };

  const close = () => void closeQuick().catch(() => undefined);

  const problem = error && (
    <p role="alert" className="error" data-testid="quick-extract-error">
      {error}
    </p>
  );

  if (plan !== null) {
    return (
      <>
        <ExtractChoices
          plan={plan}
          busy={busy}
          testIdPrefix="extract"
          onChoose={(choice) => {
            setBusy(true);
            begin(choice).catch(failed);
          }}
          onNewFolder={() => {
            setPlan(null);
            setNewFolder(true);
            extract(true);
          }}
          onChangeFolder={() => setPlan(null)}
          onCancel={close}
        />
        {problem}
      </>
    );
  }

  return (
    <form className="quick-form quick-extract" data-testid="quick-extract-form" onSubmit={submit}>
      <p className="note" data-testid="quick-extract-what">
        {start.format === null
          ? tc(versions.length, "quick.extractVersionOne", "quick.extractVersionMany")
          : `${start.format} · ${tc(start.entries ?? 0, "common.itemOne", "common.itemMany")}`}
      </p>
      <label>
        {t("extract.toFolder")}
        <span className="quick-row">
          <input
            ref={folderRef}
            type="text"
            value={folder}
            spellCheck={false}
            autoComplete="off"
            data-testid="quick-extract-folder"
            disabled={busy}
            onChange={(e) => setFolder(e.target.value)}
          />
          <button type="button" data-testid="quick-extract-browse" disabled={busy} onClick={browse}>
            {t("extract.toBrowse")}
          </button>
        </span>
      </label>
      <p
        className="note quick-extract-preview"
        aria-live="polite"
        data-testid="quick-extract-preview"
        data-state={preview?.state ?? "none"}
        title={preview?.state === "ready" ? preview.target : undefined}
      >
        {previewText(preview, newFolder)}
      </p>
      <label className="quick-check">
        <input
          type="checkbox"
          checked={newFolder}
          data-testid="quick-extract-new-folder"
          disabled={busy}
          onChange={(e) => setNewFolder(e.target.checked)}
        />
        {t("extract.toNewFolder")}
      </label>
      {/* A new folder is empty: nothing can be in the way. */}
      {!newFolder && (
        <label className="quick-extract-option">
          <span>{t("quick.extractExisting")}</span>
          <select
            data-testid="quick-extract-existing"
            value={existing}
            disabled={busy}
            onChange={(e) => setExisting(e.target.value as Existing)}
          >
            <option value="ask">{t("quick.extractAsk")}</option>
            <option value="add_new">{t("quick.extractKeep")}</option>
            <option value="replace">{t(onWindows() ? "quick.extractReplaceRecycleBin" : "quick.extractReplaceTrash")}</option>
          </select>
        </label>
      )}
      {versions.length > 1 && (
        <label className="quick-extract-option">
          <span>{t("quick.extractVersion")}</span>
          <select
            data-testid="quick-extract-version"
            value={seq}
            disabled={busy}
            onChange={(e) => setSeq(Number(e.target.value))}
          >
            {[...versions].reverse().map((v) => (
              <option key={v.seq} value={v.seq}>
                {t(v.seq === head ? "browser.commitHead" : "browser.commit", { seq: v.seq })}
                {v.time === null ? "" : ` · ${formatTime(v.time)}`}
              </option>
            ))}
          </select>
        </label>
      )}
      <label className="quick-check">
        <input
          type="checkbox"
          checked={openFolder}
          data-testid="quick-open-when-done"
          disabled={busy}
          onChange={(e) => toggleOpenFolder(e.target.checked)}
        />
        {t("quick.openWhenDone")}
      </label>
      {problem}
      <div className="actions">
        <button type="submit" className="primary" data-testid="quick-extract-ok" disabled={!canExtract}>
          {t("extract.confirm")}
        </button>
        <button type="button" data-testid="quick-extract-cancel" disabled={busy} onClick={close}>
          {t("common.cancel")}
        </button>
      </div>
    </form>
  );
}
