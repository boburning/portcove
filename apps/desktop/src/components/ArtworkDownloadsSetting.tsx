import { useEffect, useId, useRef, useState } from "react";
import { desktopApi } from "../api";
import { useAppTranslation } from "../localization";
import { Checkbox } from "./ui/checkbox";
import { SettingsRow } from "./ui/patterns";

/**
 * One host preference governs every artwork download Portcove starts: covers,
 * catalog images and mod thumbnails. Core enforces it natively; this control
 * only shows and changes the saved choice.
 */
export function ArtworkDownloadsSetting() {
  const { t } = useAppTranslation("settings");
  const checkboxId = useId();
  const [enabled, setEnabled] = useState<boolean>();
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState<"read" | "save">();
  const active = useRef(true);

  useEffect(() => {
    active.current = true;
    void desktopApi.artworkDownloads().then(
      (value) => {
        if (active.current) setEnabled(value);
      },
      () => {
        if (active.current) setFailed("read");
      },
    );
    return () => {
      active.current = false;
    };
  }, []);

  const choose = async (next: boolean) => {
    if (saving) return;
    setSaving(true);
    setFailed(undefined);
    try {
      const saved = await desktopApi.setArtworkDownloads(next);
      if (active.current) setEnabled(saved);
    } catch {
      if (active.current) setFailed("save");
    } finally {
      if (active.current) setSaving(false);
    }
  };

  return (
    <SettingsRow>
      <h2>{t("artworkDownloads.title")}</h2>
      <label
        htmlFor={checkboxId}
        className="flex min-h-10 cursor-pointer items-start gap-3 rounded-pc-md bg-[var(--color-bg-subtle)] p-3"
      >
        <Checkbox
          data-focusable
          className="mt-0.5"
          id={checkboxId}
          aria-labelledby={`${checkboxId}-label`}
          aria-describedby={`${checkboxId}-description`}
          checked={enabled ?? false}
          disabled={saving || enabled === undefined}
          onCheckedChange={(checked) => void choose(checked)}
        />
        <span className="grid gap-0.5">
          <span id={`${checkboxId}-label`} className="font-bold text-pc-foreground">
            {t("artworkDownloads.label")}
          </span>
          <span id={`${checkboxId}-description`}>{t("artworkDownloads.description")}</span>
        </span>
      </label>
      {failed && (
        <p role="alert">
          {failed === "read" ? t("artworkDownloads.readFailed") : t("artworkDownloads.saveFailed")}
        </p>
      )}
    </SettingsRow>
  );
}
