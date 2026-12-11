import { useEffect, useId, useRef, useState } from "react";

import { Panel } from "../a11y/Panel";
import { errorText } from "../browser/format";
import { t, tc } from "../i18n";
import type { ArchiveSummary } from "../ipc/browse";
import { cancelJob, startJob } from "../ipc/jobs";
import type { JobEvent } from "../ipc/jobs";
import { chooseVersionExport } from "../ipc/versionexport";
import type { ExportTargetView } from "../ipc/versionexport";
import type { ArchiveFormat, CompressionPreset } from "../ipc/write";
import { InlineDetails } from "../result/Result";
import type { ResultView } from "../result/details";
import { LevelSelect } from "../write/FormatFields";
import { fitPreset, formatLabel } from "../write/format";
import { exportView } from "../write/messages";

/** The formats a version is exported as, in the order shown (never `.mochi`). */
export const EXPORT_FORMATS: readonly ArchiveFormat[] = ["zip", "tar", "tar_gz", "tar_zst"];

type Phase =
  | { at: "form" }
  | { at: "running"; job: number | null; writing: boolean; cancelling: boolean }
  | { at: "done"; view: ResultView }
  | { at: "cancelled" }
  | { at: "failed"; message: string };

/**
 * Export as ZIP or tar (owner request 2026-12-10): "send as ZIP" for someone who has no MOCHI.
 * The selected entries (or the whole version on screen) are extracted by Rust into a temporary
 * folder through the Extract code, written as the chosen format to the file chosen in Rust's save
 * dialog, and the folder is deleted. The result says what was written, never a MOCHI status; an
 * encrypted archive is said to give an unencrypted file before anything starts.
 */
export function ExportVersion({
  archive,
  seq,
  keys,
  onClose,
}: {
  archive: ArchiveSummary;
  seq: number;
  /** The selected entries' keys; empty exports the whole version. */
  keys: string[];
  onClose: () => void;
}) {
  const id = useId();
  const [format, setFormat] = useState<ArchiveFormat>("zip");
  const [level, setLevel] = useState<CompressionPreset>("balanced");
  const [wholeVersion, setWholeVersion] = useState(keys.length === 0);
  const [target, setTarget] = useState<ExportTargetView | null>(null);
  const [phase, setPhase] = useState<Phase>({ at: "form" });
  const liveRef = useRef(true);
  const jobRef = useRef<number | null>(null);

  useEffect(() => {
    liveRef.current = true;
    return () => {
      liveRef.current = false;
      // Closing the window stops an export that is still running; nothing is left behind.
      if (jobRef.current !== null) void cancelJob(jobRef.current);
    };
  }, []);

  const chooseFormat = (next: ArchiveFormat) => {
    setFormat(next);
    setLevel((l) => fitPreset(next, l));
    // The chosen name carries the old extension: choose again.
    setTarget(null);
  };

  const saveAs = () => {
    chooseVersionExport(archive.handle, format).then(
      (chosen) => {
        if (chosen !== null && liveRef.current) setTarget(chosen);
      },
      (e: unknown) => {
        if (liveRef.current) setPhase({ at: "failed", message: errorText(t("exportVersion.chooseFailed"), e) });
      },
    );
  };

  const onEvent = (e: JobEvent) => {
    if (!liveRef.current) return;
    if (e.event === "progress") {
      const writing = e.phase === "export_scan" || e.phase === "export";
      setPhase((p) => (p.at === "running" ? { ...p, writing } : p));
      return;
    }
    if (e.event !== "finished") return;
    jobRef.current = null;
    const o = e.outcome;
    if (o.status === "completed" && o.export) {
      setTarget(null);
      setPhase({ at: "done", view: exportView(o.export) });
    } else if (o.status === "cancelled") setPhase({ at: "cancelled" });
    else if (o.status === "failed") setPhase({ at: "failed", message: errorText(t("exportVersion.failed"), o) });
    else setPhase({ at: "failed", message: t("exportVersion.failed") });
  };

  const start = () => {
    setPhase({ at: "running", job: null, writing: false, cancelling: false });
    startJob(
      { kind: "export_version", handle: archive.handle, seq, keys: wholeVersion ? [] : keys, format, level },
      onEvent,
    ).then(
      (job) => {
        jobRef.current = job;
        if (liveRef.current) setPhase((p) => (p.at === "running" ? { ...p, job } : p));
      },
      (e: unknown) => {
        if (liveRef.current) setPhase({ at: "failed", message: errorText(t("exportVersion.failed"), e) });
      },
    );
  };

  const cancel = () => {
    if (phase.at !== "running" || phase.job === null) return;
    setPhase({ ...phase, cancelling: true });
    void cancelJob(phase.job);
  };

  return (
    <Panel heading={t("exportVersion.heading")} testId="export-version" className="scan-dialog" onClose={onClose}>
      {phase.at === "form" || phase.at === "failed" ? (
        <form
          className="scan-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (target !== null) start();
          }}
        >
          <fieldset className="export-what">
            <legend>{t("exportVersion.what")}</legend>
            {keys.length > 0 && (
              <label>
                <input
                  type="radio"
                  name={`${id}-what`}
                  data-testid="export-selected"
                  checked={!wholeVersion}
                  onChange={() => setWholeVersion(false)}
                />{" "}
                {tc(keys.length, "exportVersion.selectedOne", "exportVersion.selectedMany")}
              </label>
            )}
            <label>
              <input
                type="radio"
                name={`${id}-what`}
                data-testid="export-whole"
                checked={wholeVersion}
                onChange={() => setWholeVersion(true)}
              />{" "}
              {t("exportVersion.whole", { seq })}
            </label>
          </fieldset>

          <label>
            {t("write.format")}{" "}
            <select
              data-testid="export-format"
              value={format}
              onChange={(e) => {
                const next = EXPORT_FORMATS.find((f) => f === e.target.value);
                if (next) chooseFormat(next);
              }}
            >
              {EXPORT_FORMATS.map((f) => (
                <option key={f} value={f}>
                  {formatLabel(f)}
                </option>
              ))}
            </select>
          </label>
          <LevelSelect
            value={level}
            format={format}
            onChange={setLevel}
            testId="export-level"
            label={t("exportVersion.level")}
          />

          <div className="scan-row-head">
            <span id={`${id}-file`}>{t("exportVersion.file")}</span>
            <button type="button" data-testid="export-save-as" onClick={saveAs}>
              {t("exportVersion.saveAs")}
            </button>
          </div>
          <p aria-labelledby={`${id}-file`} data-testid="export-target" title={target?.location.text}>
            {target === null ? t("exportVersion.noFile") : target.name.text}
          </p>

          {archive.profile.encrypted && (
            <p className="warning" data-testid="export-not-encrypted">
              {t("exportVersion.notEncrypted")}
            </p>
          )}
          <p className="note">{t("exportVersion.how")}</p>
          {phase.at === "failed" && (
            <p role="alert" className="error" data-testid="export-error">
              {phase.message}
            </p>
          )}
          <div className="actions dialog-actions">
            <button type="button" onClick={onClose}>
              {t("exportVersion.cancel")}
            </button>
            <button type="submit" className="primary" data-testid="export-start" disabled={target === null}>
              {t("exportVersion.ok")}
            </button>
          </div>
        </form>
      ) : phase.at === "running" ? (
        <div className="scan-running" data-testid="export-running">
          <p role="status">
            {phase.cancelling
              ? t("exportVersion.cancelling")
              : phase.writing
                ? t("exportVersion.writing", { name: target?.name.text ?? "" })
                : t("exportVersion.extracting")}
          </p>
          <progress aria-label={t("exportVersion.heading")} />
          <div className="actions dialog-actions">
            <button
              type="button"
              data-testid="export-cancel"
              disabled={phase.job === null || phase.cancelling}
              onClick={cancel}
            >
              {t("exportVersion.cancel")}
            </button>
          </div>
        </div>
      ) : phase.at === "cancelled" ? (
        <div className="scan-result">
          <p role="status" data-testid="export-cancelled">
            {t("exportVersion.cancelled")}
          </p>
          <div className="actions dialog-actions">
            <button type="button" onClick={() => setPhase({ at: "form" })}>
              {t("exportVersion.again")}
            </button>
            <button type="button" className="primary" onClick={onClose}>
              {t("exportVersion.close")}
            </button>
          </div>
        </div>
      ) : (
        <div className="scan-result" data-testid="export-result">
          <p role="status" className={phase.view.warn ? "scan-verdict scan-attention" : "scan-verdict"} data-testid="export-line">
            {phase.view.line}
          </p>
          <InlineDetails prefix="export" details={phase.view.details} />
          <div className="actions dialog-actions">
            <button type="button" onClick={() => setPhase({ at: "form" })}>
              {t("exportVersion.again")}
            </button>
            <button type="button" className="primary" data-testid="export-close" onClick={onClose}>
              {t("exportVersion.close")}
            </button>
          </div>
        </div>
      )}
    </Panel>
  );
}
