import { useId } from "react";

import { t } from "../i18n";
import { SettingRow } from "./Row";
import { isThemeChoice, setTheme, useTheme } from "./themeChoice";

/**
 * Appearance (owner request 2026-12-23): light, dark, or as the system. Applies at once in
 * every window.
 */
export function Theme() {
  const theme = useTheme();
  const id = useId();
  const noteId = useId();
  return (
    <SettingRow
      title={t("settings.themeLabel")}
      titleFor={id}
      description={t("settings.themeShort")}
      descriptionId={noteId}
      more={t("settings.themeNote")}
    >
      <select
        id={id}
        data-testid="theme-select"
        aria-describedby={noteId}
        value={theme}
        onChange={(e) => {
          if (isThemeChoice(e.target.value)) setTheme(e.target.value);
        }}
      >
        <option value="system">{t("settings.themeSystem")}</option>
        <option value="light">{t("settings.themeLight")}</option>
        <option value="dark">{t("settings.themeDark")}</option>
      </select>
    </SettingRow>
  );
}
