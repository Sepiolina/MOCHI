import { useEffect, useState } from "react";

import { errorText } from "../browser/format";
import { t } from "../i18n";
import type { ExtractToPreview } from "../ipc/start";

/** How long typing pauses before the folder is looked at again. */
const PREVIEW_DELAY_MS = 180;

/**
 * What the folder typed would do, looked at again a moment after typing pauses; `null` until
 * there is an answer for `destination` as it stands (an answer for an earlier text is dropped).
 * Keep `destination` and `look` stable between renders.
 */
export function useFolderPreview<T extends object>(
  destination: T | null,
  look: (destination: T) => Promise<ExtractToPreview>,
): ExtractToPreview | null {
  const [validated, setValidated] = useState<{ destination: T; preview: ExtractToPreview } | null>(null);
  useEffect(() => {
    if (destination === null) return;
    let live = true;
    const timer = setTimeout(() => {
      look(destination).then(
        (preview) => {
          if (live) setValidated({ destination, preview });
        },
        (e: unknown) => {
          if (live) setValidated({ destination, preview: { state: "invalid", reason: errorText(t("extract.toFailed"), e) } });
        },
      );
    }, PREVIEW_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [destination, look]);
  return validated && validated.destination === destination ? validated.preview : null;
}

/** The last part of a folder path as shown (either separator). */
function lastPart(path: string): string {
  const parts = path.split(/[\\/]/).filter((p) => p !== "");
  return parts.at(-1) ?? path;
}

/**
 * The line under the folder field: what extraction will do with the folder typed. The field already
 * shows the path, so the line names only the folder that matters; the whole path is its tooltip.
 */
export function previewText(p: ExtractToPreview | null, newFolder: boolean): string {
  if (p === null) return "";
  if (p.state === "invalid") return p.reason;
  const name = lastPart(p.target);
  if (p.taken !== null) return t("extract.toPreviewTaken", { name: p.taken, target: name });
  if (p.creates) return newFolder ? t("extract.toPreviewCreateWith", { target: name }) : t("extract.toPreviewCreate");
  return newFolder ? t("extract.toPreviewNew", { target: name }) : t("extract.toPreviewInto");
}
