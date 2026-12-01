import { useState } from "react";
import { useAppTranslation } from "../../localization";

const minuteMs = 60_000;

/**
 * "Last played …" from Core's recorded launch (epoch seconds), in the app
 * language. The time is read once per mount. Absent, zero or future times
 * have no label.
 */
export function useLastPlayedLabel(launchedAt: number | null | undefined) {
  const { t, i18n } = useAppTranslation("browsing");
  const [now] = useState(Date.now);
  if (!launchedAt) return undefined;
  const minutes = Math.floor((now - launchedAt * 1000) / minuteMs);
  if (!Number.isFinite(minutes) || minutes < 0) return undefined;
  const elapsed = new Intl.RelativeTimeFormat(i18n.resolvedLanguage, { numeric: "auto" });
  const when =
    minutes >= 60 * 24
      ? elapsed.format(-Math.floor(minutes / (60 * 24)), "day")
      : minutes >= 60
        ? elapsed.format(-Math.floor(minutes / 60), "hour")
        : elapsed.format(-minutes, "minute");
  return t("hero.lastPlayed", { when });
}
