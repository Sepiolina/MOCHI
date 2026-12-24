// Looking at a file inside an archive without extracting it (owner request 2026-12-23): a
// double click, Enter, or the list's menu, in a MOCHI archive and in a foreign one. What comes
// back is shown as text or drawn on a canvas, and never becomes markup or a URL.
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test, vi } from "vitest";

import { Browser } from "../browser/Browser";
import { ForeignBrowser } from "../foreign/ForeignBrowser";
import type { ArchiveSummary, EntryRow } from "../ipc/browse";
import type { PreviewView } from "../ipc/preview";
import { drawnSize } from "./Preview";

const hex = (s: string) => Array.from(new TextEncoder().encode(s), (b) => b.toString(16).padStart(2, "0")).join("");
const HOSTILE = '<img src=x onerror="alert(1)">';

const SUMMARY: ArchiveSummary = {
  handle: 3,
  file_name: "a.mochi",
  archive_id: "ab".repeat(16),
  profile: { tar_compatible: false, encrypted: false, redundancy_percent: null },
  commits: [{ seq: 0, commit_id: "0".repeat(64), time: null, checkpoint: true, retained: true, expired: false, holds: [] }],
  retention_error: null,
};

const row = (name: string, kind: "file" | "directory" = "file"): EntryRow => ({
  key: hex(name),
  name: { text: name, verbatim: true },
  kind,
  size: "100",
  child_dirs: 0,
  child_files: 0,
});
const ROOT = [row("docs", "directory"), row("a.txt"), row(HOSTILE)];

const text = (s: string, more: Partial<Extract<PreviewView, { kind: "text" }>> = {}): PreviewView => ({
  kind: "text",
  text: s,
  truncated: false,
  lossy: false,
  markdown: null,
  ...more,
});

/** `answer` is what Rust says to a preview; a thrown value rejects the call. */
function backend(answer: () => unknown) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    switch (cmd) {
      case "staged_sources":
        return { items: [], destination: null, default_destination: null, format: "mochi" };
      case "recent_archives":
        return [];
      case "open_archive":
        return { status: "opened", archive: SUMMARY };
      case "open_snapshot":
        return { seq: 0, commit_id: "0".repeat(64), entries: 3, root_dirs: 1, root_files: 2, catalog_source: { source: "image" } };
      case "list_children":
        return { total: ROOT.length, offset: a.offset, entries: ROOT.slice(Number(a.offset), Number(a.offset) + Number(a.limit)) };
      case "extract_wizard_setup":
        return { destination: "/home/me/Desktop", recent: [] };
      case "open_foreign_archive":
        return {
          handle: 5, file_name: "a.zip", format: "ZIP", entries: 2, complete: true, stop_reason: null, notes: [],
          checks: "CRC32 per entry", opened_with_password: false, weak_encryption: false,
          dimensions: { recoverability: "UNSUPPORTED", freshness: "UNSUPPORTED", retention: "UNSUPPORTED" },
        };
      case "foreign_children":
        return {
          total: 2, offset: 0,
          entries: [
            { ...row("z.txt"), encryption: null, note: null },
            { ...row("../evil"), encryption: null, note: "will not be extracted: it leaves the folder" },
          ],
        };
      case "preview_entry":
      case "preview_foreign_entry":
        return answer();
      default:
        return null;
    }
  });
  return calls;
}

afterEach(() => {
  clearMocks();
  vi.unstubAllGlobals();
});

async function openIt(answer: () => unknown) {
  const user = userEvent.setup();
  const calls = backend(answer);
  render(<Browser foreign={<ForeignBrowser />} />);
  await user.click(screen.getByTestId("open-archive"));
  const rows = await screen.findAllByTestId("entry");
  return { user, calls, rows };
}

const previews = (calls: { cmd: string; args: Record<string, unknown> }[]) =>
  calls.filter((c) => c.cmd.startsWith("preview")).map((c) => [c.cmd, c.args]);

test("a double click shows the file's text, as text, and closing it stops the read", async () => {
  const { user, calls, rows } = await openIt(() => text(`${HOSTILE}\n<script>alert(1)</script>`));
  await user.dblClick(rows[1] as HTMLElement);
  expect(await screen.findByTestId("preview-text")).toHaveTextContent(`${HOSTILE} <script>alert(1)</script>`);
  expect(previews(calls)).toEqual([["preview_entry", { handle: 3, seq: 0, key: hex("a.txt") }]]);
  expect(screen.getByTestId("preview").querySelectorAll("img, script, [src], [href]")).toHaveLength(0);
  expect(screen.queryByTestId("preview-truncated")).toBeNull();
  await user.keyboard("{Escape}");
  expect(screen.queryByTestId("preview")).toBeNull();
  expect(calls.some((c) => c.cmd === "cancel_preview")).toBe(true);
});

test("a Markdown file shows rendered, and as code with one click; nothing in it can open or load", async () => {
  const source = `# Title\n\n${HOSTILE} [go](javascript:alert(1)) ![a cat](https://example.com/cat.png)`;
  const { user, rows } = await openIt(() =>
    text(source, {
      markdown: {
        cut: false,
        nodes: [
          { t: "heading", level: 1, children: [{ t: "text", text: "Title" }] },
          {
            t: "group",
            tag: "paragraph",
            children: [
              { t: "html", text: HOSTILE },
              { t: "link", url: "javascript:alert(1)", children: [{ t: "group", tag: "strong", children: [{ t: "text", text: "go" }] }] },
              { t: "image", alt: "a cat" },
              { t: "break" },
              { t: "code", text: "x = 1" },
            ],
          },
          { t: "list", start: 3, children: [{ t: "group", tag: "item", children: [{ t: "task", checked: true }, { t: "text", text: "done" }] }] },
          { t: "code_block", text: "<b>not bold</b>" },
          { t: "rule" },
          {
            t: "group",
            tag: "table",
            children: [
              { t: "group", tag: "head_row", children: [{ t: "cell", align: null, children: [{ t: "text", text: "Name" }] }] },
              { t: "group", tag: "row", children: [{ t: "cell", align: "right", children: [{ t: "text", text: "one" }] }] },
            ],
          },
        ],
      },
    }),
  );
  await user.dblClick(rows[1] as HTMLElement);
  const shown = within(await screen.findByTestId("preview-markdown"));
  expect(shown.getByRole("heading", { name: "Title", level: 4 })).toBeInTheDocument();
  expect(shown.getByText(HOSTILE)).toBeInTheDocument();
  expect(shown.getByText("go").tagName).toBe("STRONG");
  expect(shown.queryByRole("link")).toBeNull();
  expect(shown.getByText("[Picture: a cat]")).toBeInTheDocument();
  expect(shown.getByRole("list")).toHaveAttribute("start", "3");
  expect(shown.getByText("Done")).toBeInTheDocument();
  expect(shown.getByText("<b>not bold</b>").tagName).toBe("PRE");
  expect(shown.getByRole("columnheader", { name: "Name" })).toBeInTheDocument();
  expect(shown.getByRole("cell", { name: "one" })).toHaveClass("md-right");
  expect(screen.getByTestId("preview-inert")).toBeInTheDocument();
  expect(screen.getByTestId("preview").querySelectorAll("a, img, script, [src], [href]")).toHaveLength(0);

  await user.click(screen.getByRole("button", { name: "Code" }));
  expect(screen.getByRole("button", { name: "Code" })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByTestId("preview-text").textContent).toBe(source);
  expect(screen.queryByTestId("preview-markdown")).toBeNull();
  expect(screen.queryByTestId("preview-inert")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Rendered" }));
  expect(screen.getByTestId("preview-markdown")).toBeInTheDocument();
});

test("a Markdown file cut while rendering says so there only; other text has no switch", async () => {
  let md = true;
  const { user, rows } = await openIt(() => text("x", md ? { markdown: { nodes: [{ t: "text", text: "x" }], cut: true } } : {}));
  await user.dblClick(rows[1] as HTMLElement);
  expect(await screen.findByTestId("preview-truncated")).toBeInTheDocument();
  await user.click(screen.getByTestId("preview-mode-code"));
  expect(screen.queryByTestId("preview-truncated")).toBeNull();
  await user.keyboard("{Escape}");
  md = false;
  await user.dblClick(screen.getAllByTestId("entry")[1] as HTMLElement);
  expect(await screen.findByTestId("preview-text")).toHaveTextContent("x");
  expect(screen.queryByTestId("preview-mode")).toBeNull();
});

test("Enter previews a file and still opens a folder; a hostile name stays text", async () => {
  const { user, calls, rows } = await openIt(() => text("x", { truncated: true, lossy: true }));
  rows[2]?.focus();
  await user.keyboard("{Enter}");
  const heading = within(await screen.findByTestId("preview")).getByRole("heading");
  expect(heading).toHaveTextContent(HOSTILE);
  expect(await screen.findByTestId("preview-truncated")).toBeInTheDocument();
  expect(screen.getByTestId("preview-lossy")).toBeInTheDocument();
  await user.click(screen.getByTestId("preview-close"));
  screen.getAllByTestId("entry")[0]?.focus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(calls.some((c) => c.cmd === "list_children" && c.args.dir === hex("docs"))).toBe(true));
  expect(previews(calls)).toHaveLength(1);
});

test("the menu previews one selected file; a folder or several entries turn it off with the reason", async () => {
  const { user, rows } = await openIt(() => text("hello"));
  fireEvent.contextMenu(rows[0] as HTMLElement);
  expect(await screen.findByTestId("menu-preview")).toHaveAttribute("aria-disabled", "true");
  expect(screen.getByTestId("menu-preview")).toHaveAttribute("title", "Select one file first");
  await user.keyboard("{Escape}");
  fireEvent.contextMenu(rows[1] as HTMLElement);
  await user.click(await screen.findByTestId("menu-preview"));
  expect(await screen.findByTestId("preview-text")).toHaveTextContent("hello");
});

test("what cannot be shown says why, and offers Extract to... for that file alone", async () => {
  const { user, rows } = await openIt(() => ({ kind: "unsupported" }));
  await user.click(rows[0] as HTMLElement);
  rows[1]?.focus();
  await user.keyboard("{Enter}");
  expect(await screen.findByTestId("preview-none")).toHaveTextContent("MOCHI can preview text and");
  await user.click(screen.getByTestId("preview-extract"));
  expect(screen.queryByTestId("preview")).toBeNull();
  expect(await screen.findByTestId("extract-to-what")).toHaveTextContent(/1|selected entry/);
});

test("a file that failed its check is an error, with none of its content", async () => {
  const { user, rows } = await openIt(() => {
    throw { code: "CONTENT_INTEGRITY_FAILED", message: "the file does not match its hash" };
  });
  await user.dblClick(rows[1] as HTMLElement);
  expect(await screen.findByTestId("preview-error")).toHaveTextContent("CONTENT_INTEGRITY_FAILED");
  expect(screen.queryByTestId("preview-text")).toBeNull();
});

test("an image is drawn on a canvas; one the webview cannot decode says so", async () => {
  const image: PreviewView = { kind: "image", mime: "image/png", width: 4000, height: 1000, data: btoa("bytes") };
  const decode = vi.fn<(b: Blob) => Promise<unknown>>(() => Promise.resolve({ width: 4000, height: 1000, close: () => undefined }));
  vi.stubGlobal("createImageBitmap", decode);
  const drawImage = vi.fn();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage } as unknown as null);
  const { user, rows } = await openIt(() => image);
  await user.dblClick(rows[1] as HTMLElement);
  const canvas = await screen.findByRole("img", { name: "Image a.txt" });
  await waitFor(() => expect(drawImage).toHaveBeenCalledOnce());
  expect(decode.mock.calls[0]?.[0]).toMatchObject({ type: "image/png", size: 5 });
  expect(canvas).toHaveAttribute("width", "2048");
  expect(canvas).toHaveAttribute("height", "512");
  expect(screen.getByTestId("preview-note")).toHaveTextContent("4,000 × 1,000 pixels");
  await user.keyboard("{Escape}");
  decode.mockRejectedValueOnce(new Error("bad image"));
  await user.dblClick(screen.getAllByTestId("entry")[1] as HTMLElement);
  expect(await screen.findByTestId("preview-none")).toHaveTextContent("This image could not be shown");
});

test("an image is never enlarged, and never drawn with a side of 0", () => {
  expect(drawnSize(16, 16)).toEqual({ width: 16, height: 16 });
  expect(drawnSize(50_000, 1)).toEqual({ width: 2048, height: 1 });
});

test("a file in a ZIP is previewed too; an entry that would not be extracted is not", async () => {
  const user = userEvent.setup();
  const calls = backend(() => text("zipped"));
  render(<Browser foreign={<ForeignBrowser />} />);
  await user.click(screen.getByTestId("toolbar-more"));
  await user.click(screen.getByTestId("menu-foreign"));
  const rows = await screen.findAllByTestId("foreign-entry");
  await user.dblClick(rows[1] as HTMLElement);
  expect(screen.queryByTestId("preview")).toBeNull();
  await user.dblClick(rows[0] as HTMLElement);
  expect(await screen.findByTestId("preview-text")).toHaveTextContent("zipped");
  expect(previews(calls)).toEqual([["preview_foreign_entry", { handle: 5, key: hex("z.txt") }]]);
});
