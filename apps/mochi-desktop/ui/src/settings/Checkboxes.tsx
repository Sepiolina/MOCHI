import { useId } from "react";

import { t } from "../i18n";
import { SettingRow } from "./Row";
import { setCheckboxes, useCheckboxes } from "./checkboxChoice";

/**
 * Item check boxes (owner request 2026-12-25): tick entries of an archive one by one, without
 * holding Ctrl, as in the file manager. Off by default. Applies at once in every window.
 */
export function Checkboxes() {
  const on = useCheckboxes();
  const id = useId();
  const noteId = useId();
  return (
    <SettingRow
      title={t("settings.checkboxesLabel")}
      titleFor={id}
      description={t("settings.checkboxesShort")}
      descriptionId={noteId}
      more={t("settings.checkboxesNote")}
    >
      <input
        id={id}
        type="checkbox"
        className="switch"
        data-testid="checkboxes-switch"
        aria-describedby={noteId}
        checked={on}
        onChange={(e) => setCheckboxes(e.target.checked)}
      />
    </SettingRow>
  );
}
