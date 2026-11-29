import { useEffect, useRef, useState } from "react";
import { desktopApi } from "../api";
import { providerThumbnailUrl } from "../artwork-cache";

/** Decoded thumbnails kept for revisits across pages, views and provider switches. */
export const maximumProviderThumbnails = 240;
const shown = new Map<string, string>();
const pending = new Map<string, Promise<string | undefined>>();
/** Images that could not be shown this session, so scrolling does not request them again. */
const failed = new Set<string>();

function remember(key: string, image: string) {
  shown.delete(key);
  shown.set(key, image);
  while (shown.size > maximumProviderThumbnails) {
    const oldest = shown.keys().next().value;
    if (oldest === undefined) break;
    shown.delete(oldest);
  }
}

function load(provider: string, url: string, generation: number) {
  const key = JSON.stringify([generation, provider, url]);
  const existing = pending.get(key);
  if (existing) return existing;
  // Core checks the provider's image host, fetches without credentials, and
  // honors the player's artwork download choice. A miss shows the placeholder.
  const request = desktopApi
    .providerArtworkThumbnail(provider, url, generation)
    .then(
      (thumbnail) => {
        const image = providerThumbnailUrl(thumbnail);
        remember(key, image);
        return image;
      },
      (error: unknown) => {
        // Turning downloads back on should load the image on its next view.
        const details =
          typeof error === "object" && error !== null && "details" in error
            ? error.details
            : undefined;
        const has = (key: string) =>
          typeof details === "object" && details !== null && key in details;
        const code =
          typeof error === "object" && error !== null && "code" in error ? error.code : undefined;
        // A transient or busy failure, or downloads being off, may succeed later.
        const lasting =
          !has("artwork_downloads_off") && !has("artwork_retry_after") && code !== "conflict";
        if (lasting) failed.add(key);
        return undefined;
      },
    )
    .finally(() => pending.delete(key));
  pending.set(key, request);
  return request;
}

/** For tests: forget every retained thumbnail. */
export function resetProviderArtwork() {
  shown.clear();
  pending.clear();
  failed.clear();
}

/**
 * A mod provider listing image. The webview never requests the provider's image
 * host: the thumbnail is requested from Core only once the element is visible
 * and its view is active, so hidden tabs, pages and lazy rows start no download.
 */
export function useProviderArtwork(
  provider: string,
  url: string | null | undefined,
  generation: number,
  active = true,
) {
  const key = url ? JSON.stringify([generation, provider, url]) : undefined;
  const [loaded, setLoaded] = useState<{ key: string; image: string }>();
  const [visibleKey, setVisibleKey] = useState<string>();
  const element = useRef<HTMLElement | null>(null);
  const observable = typeof IntersectionObserver !== "undefined";
  const visible = active && Boolean(key) && (!observable || visibleKey === key);
  const image = key ? (loaded?.key === key ? loaded.image : shown.get(key)) : undefined;

  useEffect(() => {
    const target = element.current;
    if (!target || !active || !key || !observable) return;
    const observer = new IntersectionObserver(
      (entries) => setVisibleKey(entries.some((entry) => entry.isIntersecting) ? key : undefined),
      { rootMargin: "200px" },
    );
    observer.observe(target);
    return () => observer.disconnect();
  }, [active, key, observable]);

  useEffect(() => {
    if (!url || !key || !visible || shown.has(key) || failed.has(key)) return;
    let current = true;
    void load(provider, url, generation).then((next) => {
      if (current && next) setLoaded({ key, image: next });
    });
    return () => {
      current = false;
    };
  }, [provider, url, key, generation, visible]);

  return { image, ref: element };
}
