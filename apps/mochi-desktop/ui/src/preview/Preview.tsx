import { useEffect, useRef, useState } from "react";

import { Panel } from "../a11y/Panel";
import { errorText } from "../browser/format";
import { Name } from "../browser/Name";
import { formatNumber, t } from "../i18n";
import type { NameText } from "../ipc/browse";
import { cancelPreview } from "../ipc/preview";
import type { PreviewView } from "../ipc/preview";
import { Rendered } from "./Rendered";

/** Longest side of the canvas an image is drawn on; the window is never larger than this. */
const MAX_SIDE = 2048;

/** The size an image is drawn at: its own, or scaled down to `MAX_SIDE`. */
export function drawnSize(width: number, height: number): { width: number; height: number } {
  const scale = Math.min(1, MAX_SIDE / Math.max(width, height, 1));
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

function bytesOf(base64: string): Uint8Array<ArrayBuffer> {
  const binary = atob(base64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i);
  return out;
}

/**
 * An image from an archive, drawn on a canvas. The bytes never reach a `src` attribute or a
 * URL, so the content policy stays as strict as it was, and a browser decodes only raster
 * images this way: no SVG, no script.
 */
function ImagePreview({ image, name }: { image: Extract<PreviewView, { kind: "image" }>; name: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let live = true;
    createImageBitmap(new Blob([bytesOf(image.data)], { type: image.mime })).then(
      (bitmap) => {
        const canvas = ref.current;
        if (live && canvas) {
          const size = drawnSize(bitmap.width, bitmap.height);
          canvas.width = size.width;
          canvas.height = size.height;
          canvas.getContext("2d")?.drawImage(bitmap, 0, 0, size.width, size.height);
        }
        bitmap.close();
      },
      () => {
        if (live) setFailed(true);
      },
    );
    return () => {
      live = false;
    };
  }, [image]);
  if (failed) return <p data-testid="preview-none">{t("preview.badImage")}</p>;
  return (
    <>
      <div className="preview-image">
        <canvas ref={ref} role="img" aria-label={t("preview.imageOf", { name })} data-testid="preview-image" />
      </div>
      <p className="note" data-testid="preview-note">
        {t("preview.dimensions", { width: formatNumber(image.width), height: formatNumber(image.height) })}
      </p>
    </>
  );
}

/** A text file: as it is, or for Markdown also rendered, with a switch between the two. */
function TextPreview({ view, name }: { view: Extract<PreviewView, { kind: "text" }>; name: string }) {
  const [mode, setMode] = useState<"rendered" | "code">("rendered");
  const { markdown } = view;
  const label = t("preview.textOf", { name });
  const rendered = markdown !== null && mode === "rendered";
  return (
    <>
      {markdown !== null && (
        <div className="find-segmented preview-mode" role="group" aria-label={t("preview.modeLabel")} data-testid="preview-mode">
          {(["rendered", "code"] as const).map((m) => (
            <button
              key={m}
              type="button"
              aria-pressed={mode === m}
              data-testid={`preview-mode-${m}`}
              className={mode === m ? "on" : undefined}
              onClick={() => setMode(m)}
            >
              {t(m === "rendered" ? "preview.modeRendered" : "preview.modeCode")}
            </button>
          ))}
        </div>
      )}
      {rendered ? (
        <Rendered markdown={markdown} label={label} />
      ) : (
        // Focusable, so the keyboard can scroll it.
        <pre className="preview-text" tabIndex={0} role="group" aria-label={label} data-testid="preview-text">
          {view.text}
        </pre>
      )}
      {view.text === "" && <p className="note">{t("preview.empty")}</p>}
      {(view.truncated || (rendered && markdown.cut)) && (
        <p role="note" className="note" data-testid="preview-truncated">
          {t("preview.truncated")}
        </p>
      )}
      {view.lossy && (
        <p role="note" className="note" data-testid="preview-lossy">
          {t("preview.lossy")}
        </p>
      )}
    </>
  );
}

/**
 * One file of an open archive, shown without extracting it (owner request 2026-12-23). The
 * caller mounts it once per file (`key`). Text is a text node like every other string from an
 * archive.
 */
export function Preview({
  name,
  load,
  onExtract,
  onClose,
}: {
  name: NameText;
  /** Reads the file (Rust). */
  load: () => Promise<PreviewView>;
  /** Extract to... for the same file; `undefined` while that is off. */
  onExtract?: (() => void) | undefined;
  onClose: () => void;
}) {
  const [view, setView] = useState<PreviewView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const loadRef = useRef(load);
  useEffect(() => {
    let live = true;
    loadRef.current().then(
      (v) => {
        if (live) setView(v);
      },
      (e: unknown) => {
        if (live) setError(errorText(t("preview.failed"), e));
      },
    );
    return () => {
      live = false;
      void cancelPreview().catch(() => null);
    };
  }, []);

  return (
    <Panel heading={<Name name={name} />} testId="preview" className="preview-dialog" onClose={onClose}>
      {error !== null && (
        <p role="alert" className="error" data-testid="preview-error">
          {error}
        </p>
      )}
      {view === null && error === null && <p role="status">{t("common.loading")}</p>}
      {view?.kind === "text" && <TextPreview view={view} name={name.text} />}
      {view?.kind === "image" && <ImagePreview image={view} name={name.text} />}
      {(view?.kind === "unsupported" || view?.kind === "too_large") && (
        <p data-testid="preview-none">{t(view.kind === "too_large" ? "preview.tooLarge" : "preview.unsupported")}</p>
      )}
      <div className="actions preview-actions">
        {onExtract && (
          <button type="button" data-testid="preview-extract" onClick={onExtract}>
            {t("extract.to")}
          </button>
        )}
        <button type="button" data-testid="preview-close" onClick={onClose}>
          {t("common.close")}
        </button>
      </div>
    </Panel>
  );
}
