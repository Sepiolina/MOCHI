// Export as ZIP or tar (owner request 2026-12-10): the selection or the whole version, a file chosen
// in Rust's save dialog, the encrypted warning, and what was written, in plain words.
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { Channel } from "@tauri-apps/api/core";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test } from "vitest";

import type { ArchiveSummary } from "../ipc/browse";
import type { JobEvent } from "../ipc/jobs";
import type { ExportTargetView } from "../ipc/versionexport";
import type { ExportReportView } from "../ipc/write";
import { audit } from "../test/audit";
import { ExportVersion } from "./ExportVersion";

type Internals = { runCallback: (id: number, data: unknown) => void };
const internals = () => (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;

const archive = (encrypted = false): ArchiveSummary => ({
  handle: 4,
  file_name: "trip.mochi",
  archive_id: "cd".repeat(16),
  profile: { tar_compatible: false, encrypted, redundancy_percent: null },
  commits: [],
  retention_error: null,
});

const text = (s: string) => ({ text: s, verbatim: true });

const target = (name: string): ExportTargetView => ({ name: text(name), location: text(`/home/u/${name}`) });

const report = (over: Partial<ExportReportView> = {}): ExportReportView => ({
  format: "zip",
  name: text("trip.zip"),
  location: text("/home/u/trip.zip"),
  files: 12,
  directories: 3,
  bytes: 3_400_000,
  output_bytes: 1_200_000,
  skipped: [],
  durability_note: null,
  ...over,
});

function backend(picked: (format: string) => ExportTargetView | null = (f) => target(`trip.${f}`)) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  let channel: Channel<JobEvent> | undefined;
  let index = 0;
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    switch (cmd) {
      case "choose_version_export":
        return picked(String(a.format));
      case "start_job":
        channel = a.onEvent as Channel<JobEvent>;
        return 9;
      case "cancel_job":
        return true;
    }
    throw new Error(`unexpected command ${cmd}`);
  });
  return {
    calls,
    request: () => calls.find((c) => c.cmd === "start_job")?.args.request,
    emit: (message: JobEvent) => {
      if (!channel) throw new Error("no job");
      const id = channel.id;
      act(() => internals().runCallback(id, { index: index++, message }));
    },
  };
}

afterEach(() => clearMocks());

test("exports the selection as ZIP to the file chosen in Rust's dialog and says what was written", async () => {
  const b = backend();
  render(<ExportVersion archive={archive()} seq={2} keys={["61", "62"]} onClose={() => {}} />);
  expect(screen.getByTestId("export-selected")).toBeChecked();
  expect(screen.getByText("The 2 selected entries")).toBeInTheDocument();
  expect(screen.getByTestId("export-format")).toHaveValue("zip");
  // No .mochi in the list: that is a new archive, not an export.
  expect(screen.getByTestId("export-format").querySelectorAll("option")).toHaveLength(4);
  expect(screen.getByTestId("export-start")).toBeDisabled();
  expect(screen.queryByTestId("export-not-encrypted")).toBeNull();
  expect(audit()).toEqual([]);

  await userEvent.click(screen.getByTestId("export-save-as"));
  expect(await screen.findByText("trip.zip")).toBeInTheDocument();
  expect(b.calls.find((c) => c.cmd === "choose_version_export")?.args).toMatchObject({ handle: 4, format: "zip" });
  await userEvent.click(screen.getByTestId("export-start"));
  await waitFor(() => expect(b.request()).toBeDefined());
  expect(b.request()).toEqual({
    kind: "export_version",
    handle: 4,
    seq: 2,
    keys: ["61", "62"],
    format: "zip",
    level: "balanced",
  });
  b.emit({ event: "started", job_id: 9 });
  expect(screen.getByTestId("export-running")).toHaveTextContent("Extracting and checking");
  b.emit({ event: "progress", job_id: 9, phase: "export", completed: 0, total: 10 });
  expect(screen.getByTestId("export-running")).toHaveTextContent("Writing trip.zip");
  b.emit({ event: "finished", job_id: 9, outcome: { status: "completed", summary: "", export: report() } });
  const line = await screen.findByTestId("export-line");
  expect(line).toHaveTextContent("trip.zip");
  expect(line.textContent?.toLowerCase()).not.toMatch(/\bsafe\b|backed up|preserved|local_committed/);
});

test("the whole version is chosen when nothing is selected, and a new format asks for the file again", async () => {
  const b = backend();
  render(<ExportVersion archive={archive()} seq={1} keys={[]} onClose={() => {}} />);
  expect(screen.queryByTestId("export-selected")).toBeNull();
  expect(screen.getByTestId("export-whole")).toBeChecked();
  await userEvent.click(screen.getByTestId("export-save-as"));
  expect(await screen.findByText("trip.zip")).toBeInTheDocument();
  // Plain tar has no level; the chosen name had the old extension.
  await userEvent.selectOptions(screen.getByTestId("export-format"), "tar");
  expect(screen.getByTestId("export-level")).toBeDisabled();
  expect(screen.getByTestId("export-target")).toHaveTextContent("Not chosen yet");
  expect(screen.getByTestId("export-start")).toBeDisabled();
  await userEvent.click(screen.getByTestId("export-save-as"));
  expect(await screen.findByText("trip.tar")).toBeInTheDocument();
  await userEvent.click(screen.getByTestId("export-start"));
  await waitFor(() => expect(b.request()).toMatchObject({ keys: [], format: "tar" }));
  b.emit({ event: "finished", job_id: 9, outcome: { status: "completed", summary: "", export: report() } });
  await screen.findByTestId("export-line");
});

test("the whole version can be chosen over the selection", async () => {
  const b = backend();
  render(<ExportVersion archive={archive()} seq={1} keys={["61"]} onClose={() => {}} />);
  expect(screen.getByText("The selected entry")).toBeInTheDocument();
  await userEvent.click(screen.getByTestId("export-whole"));
  await userEvent.click(screen.getByTestId("export-save-as"));
  await screen.findByText("trip.zip");
  await userEvent.click(screen.getByTestId("export-start"));
  await waitFor(() => expect(b.request()).toMatchObject({ keys: [] }));
  b.emit({ event: "finished", job_id: 9, outcome: { status: "completed", summary: "", export: report() } });
  await screen.findByTestId("export-line");
});

test("an encrypted archive says the new file will not be encrypted", () => {
  backend();
  render(<ExportVersion archive={archive(true)} seq={1} keys={[]} onClose={() => {}} />);
  expect(screen.getByTestId("export-not-encrypted")).toHaveTextContent("the new file will not be");
});

test("a cancelled dialog keeps Export off; a failed job shows its reason and keeps the form", async () => {
  let answer: ExportTargetView | null = null;
  const b = backend(() => answer);
  render(<ExportVersion archive={archive()} seq={1} keys={[]} onClose={() => {}} />);
  await userEvent.click(screen.getByTestId("export-save-as"));
  await waitFor(() => expect(b.calls.some((c) => c.cmd === "choose_version_export")).toBe(true));
  expect(screen.getByTestId("export-start")).toBeDisabled();
  answer = target("trip.zip");
  await userEvent.click(screen.getByTestId("export-save-as"));
  await screen.findByText("trip.zip");
  await userEvent.click(screen.getByTestId("export-start"));
  await waitFor(() => expect(b.request()).toBeDefined());
  b.emit({
    event: "finished",
    job_id: 9,
    outcome: { status: "failed", code: "DESTINATION_EXISTS", message: "trip.zip already exists" },
  });
  expect(await screen.findByTestId("export-error")).toHaveTextContent("trip.zip already exists");
  expect(screen.getByTestId("export-format")).toBeInTheDocument();
});

test("cancelling says nothing was written", async () => {
  const b = backend();
  render(<ExportVersion archive={archive()} seq={1} keys={[]} onClose={() => {}} />);
  await userEvent.click(screen.getByTestId("export-save-as"));
  await screen.findByText("trip.zip");
  await userEvent.click(screen.getByTestId("export-start"));
  await waitFor(() => expect(b.request()).toBeDefined());
  b.emit({ event: "started", job_id: 9 });
  await userEvent.click(await screen.findByTestId("export-cancel"));
  expect(b.calls.some((c) => c.cmd === "cancel_job")).toBe(true);
  b.emit({ event: "finished", job_id: 9, outcome: { status: "cancelled" } });
  expect(await screen.findByTestId("export-cancelled")).toHaveTextContent("Nothing was written");
});
