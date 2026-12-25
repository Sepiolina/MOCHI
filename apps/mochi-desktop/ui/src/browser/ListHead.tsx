import type { ReactNode } from "react";

import { CaretUpIcon, FileTypeIcon, TickIcon } from "../icons";
import { t } from "../i18n";
import type { NameText } from "../ipc/browse";
import type { Keyed, Selection } from "../list/selection";
import { useCheckboxes } from "../settings/checkboxChoice";
import { iconKindOf, typeLabelOf } from "./fileKind";
import { Name } from "./Name";

/** The header's select-all check box: what it shows, and what a click on it does. */
export type SelectAll = { state: "none" | "some" | "all"; toggle: () => void };

/** Select-all for a listing of `total` rows: ticks everything, or nothing once everything is ticked. */
export function selectAllOf<T extends Keyed>(sel: Selection<T>, total: number): SelectAll {
  const state = sel.rows.length === 0 ? "none" : sel.whole || sel.rows.length >= total ? "all" : "some";
  return { state, toggle: () => (state === "all" ? sel.clear() : sel.all(total)) };
}

/**
 * The header of a file list: Name, Size, Type. It is for the eye only (the
 * list's rows say what each part is), so it is hidden from assistive
 * technology, and it sits outside the scrolling rows so it stays in view. The
 * listing arrives folders first, then files, each in name order, which is what
 * the caret shows; nothing here sorts. With item check boxes on (Settings), it
 * starts with a select-all check box, the one part that is a control.
 */
export function ListHead({ folder = false, selectAll }: { folder?: boolean; selectAll: SelectAll }) {
  const checks = useCheckboxes();
  return (
    <div
      className={["table-head", folder && "with-folder", checks && "with-checks"].filter(Boolean).join(" ")}
      aria-hidden={checks ? undefined : "true"}
    >
      {checks && (
        <input
          type="checkbox"
          className="head-check"
          data-testid="select-all"
          aria-label={t("menu.selectAll")}
          title={t("menu.selectAll")}
          checked={selectAll.state === "all"}
          ref={(el) => {
            if (el) el.indeterminate = selectAll.state === "some";
          }}
          onChange={selectAll.toggle}
        />
      )}
      <span className="col-name" aria-hidden="true">
        {t("browser.colName")}
        {!folder && <CaretUpIcon />}
      </span>
      {folder && <span className="col-folder" aria-hidden="true">{t("browser.colFolder")}</span>}
      <span className="col-size" aria-hidden="true">{t("browser.colSize")}</span>
      <span className="col-type" aria-hidden="true">{t("browser.colType")}</span>
    </div>
  );
}

/**
 * The parts of one list row, in the columns of `ListHead`: a file-type icon,
 * the name (as text), a size or item count, and the type. `kindLabel` names the
 * kind for assistive technology; the icon is decorative. The name is only ever
 * rendered as text, and the icon and the type come from a fixed lookup.
 *
 * With item check boxes on, the row starts with one. It is a drawing: the row is
 * itself a toggle button that says whether it is pressed, and a button cannot
 * hold another control. `rowHandlers` gives a click on it its meaning, and
 * `.entry.selected` in the stylesheet ticks it.
 */
export function EntryCells({
  kind,
  name,
  kindLabel,
  size,
  folder,
  after,
  selectable = true,
}: {
  kind: "directory" | "file" | "link" | "special";
  name: NameText;
  kindLabel: string;
  size: string;
  /** The folder a search hit is in (escaped text), for the results' Folder column. */
  folder?: string;
  after?: ReactNode;
  /** False for an entry that cannot be selected (its name was refused): it gets no check box. */
  selectable?: boolean;
}) {
  const checks = useCheckboxes();
  return (
    <>
      {checks && (
        <span className={selectable ? "row-check" : undefined} aria-hidden="true">
          {selectable && (
            <span className="check-box">
              <TickIcon />
            </span>
          )}
        </span>
      )}
      <span className="kind" aria-label={kindLabel}>
        <FileTypeIcon kind={iconKindOf(kind, name.text)} />
      </span>
      <span className="entry-name">
        <Name name={name} />
        {after}
      </span>
      {folder !== undefined && (
        <span className="folder" title={folder}>
          {folder === "" ? "/" : folder}
        </span>
      )}
      <span className="size">{size}</span>
      <span className="type">{typeLabelOf(kind, name.text)}</span>
    </>
  );
}
