import { desktopApi } from "./api";
import type { DesktopArtworkThumbnail } from "./api";
import type {
  ArtworkFraming,
  ArtworkSelectionFraming,
  ArtworkSlot,
  ArtworkState,
  CatalogMediaAsset,
} from "./types";
import { errorText } from "./view-model";

export interface ArtworkDisplay {
  state?: ArtworkState;
  media?: CatalogMediaAsset;
  // Display snapshots explicitly clear these fields while retaining the choice.
  image?: string | undefined;
  onImageError?: (() => void) | undefined;
  error?: string | undefined;
  stale?: boolean;
  retrying?: boolean;
  loading: boolean;
}

const empty: ArtworkDisplay = { loading: false };
/** Inactive entries retained for revisits; sized for a few hundred collection cards. */
export const maximumInactiveArtworkEntries = 256;
/** Encoded preview characters retained for inactive entries, independently of the count. */
export const maximumInactiveArtworkImageLength = 48 * 1024 * 1024;
const maximumPngBytes = 1024 * 1024;
/**
 * Cover retrieval is network-bound, so several requests overlap. Keep this equal to
 * Core's `IGDB_ARTWORK_WORK_LIMIT`: Core refuses, rather than waits on, excess work.
 */
export const maximumRemoteRequests = 6;
/**
 * Concurrent choice reads for different ports; mutations still run alone. Local
 * thumbnail decoding stays one at a time because Core refuses, rather than waits
 * on, a contended library artwork lock.
 */
export const maximumConcurrentArtworkReads = 4;

export type ArtworkPriority = () => number;

interface QueuedThumbnail {
  priority?: ArtworkPriority | undefined;
  probed?: boolean;
  attempt?: number;
  visibleOnly?: boolean;
  isCurrent: () => boolean;
  stillInterested: () => boolean;
  fetch: (cacheOnly: boolean, attempt: number) => Promise<"done" | "miss" | "retry">;
}

interface ScheduledArtworkTask {
  /** A read lane serializes one port's slots; `undefined` marks an exclusive mutation. */
  lane: string | undefined;
  start: () => Promise<void>;
}

function artworkErrorDetail(error: unknown, detail: string) {
  if (
    typeof error !== "object" ||
    error === null ||
    !("details" in error) ||
    typeof error.details !== "object" ||
    error.details === null
  )
    return undefined;
  const value: unknown = Reflect.get(error.details, detail);
  return typeof value === "string" ? value : undefined;
}

function cacheProbeArguments(
  cacheOnly: boolean,
  cacheEpoch?: string,
): [cacheOnly?: boolean, cacheEpoch?: string] {
  if (cacheEpoch) return [cacheOnly, cacheEpoch];
  return cacheOnly ? [true] : [];
}

function decodedBytes(encoded: string) {
  const padding = encoded.endsWith("==") ? 2 : Number(encoded.endsWith("="));
  return (encoded.length / 4) * 3 - padding;
}

function artworkSourceId(source: ArtworkState["resolved_source"] | undefined) {
  switch (source?.kind) {
    case "local_import":
      return source.asset_sha256;
    case "igdb_cover":
      return source.cache_id;
    case "catalog_media":
      return source.asset.sha256;
    default:
      return undefined;
  }
}

function thumbnailUrl(thumbnail: DesktopArtworkThumbnail, state: ArtworkState) {
  return verifiedThumbnailUrl(
    thumbnail,
    artworkSourceId(state.resolved_source),
    state.choice.revision,
  );
}

function verifiedThumbnailUrl(
  thumbnail: DesktopArtworkThumbnail,
  expectedId: string | undefined,
  revision: number,
) {
  const encoded = thumbnail.png_base64;
  if (
    !expectedId ||
    thumbnail.asset_sha256 !== expectedId ||
    thumbnail.choice_revision !== revision ||
    encoded.length === 0 ||
    encoded.length > 4 * Math.ceil(maximumPngBytes / 3) ||
    encoded.length % 4 !== 0 ||
    !/^[A-Za-z0-9+/]*={0,2}$/.test(encoded) ||
    decodedBytes(encoded) > maximumPngBytes
  )
    throw new Error("The artwork preview changed. Refresh to try again.");
  return `data:image/png;base64,${encoded}`;
}

/** A natively fetched mod provider thumbnail as a bounded, verified PNG data URL. */
export function providerThumbnailUrl(thumbnail: DesktopArtworkThumbnail) {
  return verifiedThumbnailUrl(thumbnail, thumbnail.asset_sha256 || undefined, 0);
}

/** Disposable display cache for one library generation. Core owns every choice. */
export class ArtworkCache {
  private entries = new Map<string, ArtworkDisplay>();
  private displaySequence = 0;
  private listeners = new Map<string, Set<() => void>>();
  private pending = new Map<string, { choice: Promise<void>; preview: Promise<void> }>();
  private scheduled: ScheduledArtworkTask[] = [];
  private runningLanes = new Set<string>();
  private exclusiveRunning = false;
  private localThumbnailTail: Promise<unknown> = Promise.resolve();
  private remoteQueued = new Map<string, QueuedThumbnail>();
  private remoteActive = new Set<string>();
  private cacheActive = new Set<string>();
  private retryTimers = new Map<string, ReturnType<typeof setTimeout>>();

  constructor(
    readonly generation: number,
    readonly catalogArtworkKey = "",
    private readonly minimumChoiceRevisions = new Map<string, number>(),
  ) {}

  /** A stable snapshot token for views subscribing to several admitted images. */
  get displayVersion() {
    return this.displaySequence;
  }

  private key(portId: string, slot: ArtworkSlot) {
    return JSON.stringify([portId, slot]);
  }

  read(portId: string, slot: ArtworkSlot): ArtworkDisplay {
    return this.entries.get(this.key(portId, slot)) ?? empty;
  }

  subscribe(portId: string, slot: ArtworkSlot, listener: () => void) {
    return this.subscribeKey(this.key(portId, slot), listener);
  }

  private subscribeKey(key: string, listener: () => void) {
    const listeners = this.listeners.get(key) ?? new Set<() => void>();
    listeners.add(listener);
    this.listeners.set(key, listeners);
    return () => {
      listeners.delete(listener);
      if (!listeners.size) this.listeners.delete(key);
      this.trim();
    };
  }

  private trim() {
    const inactive = [...this.entries].filter(([key]) => !this.listeners.has(key));
    let retainedLength = inactive.reduce(
      (total, [, value]) => total + (value.image?.length ?? 0),
      0,
    );
    // Map order is least recently published first.
    for (const [index, [key, value]] of inactive.entries()) {
      if (
        inactive.length - index <= maximumInactiveArtworkEntries &&
        retainedLength <= maximumInactiveArtworkImageLength
      )
        break;
      retainedLength -= value.image?.length ?? 0;
      this.entries.delete(key);
      this.remoteQueued.delete(key);
      this.cancelRetry(key);
    }
  }

  clearRetryTimers() {
    for (const timer of this.retryTimers.values()) clearTimeout(timer);
    this.retryTimers.clear();
  }

  private cancelRetry(key: string) {
    const timer = this.retryTimers.get(key);
    if (timer !== undefined) clearTimeout(timer);
    this.retryTimers.delete(key);
  }

  private scheduleRetry(key: string, request: QueuedThumbnail) {
    const attempt = request.attempt ?? 0;
    if (attempt >= 2 || !request.priority || !request.isCurrent()) return;
    this.cancelRetry(key);
    this.retryTimers.set(
      key,
      setTimeout(
        () => {
          this.retryTimers.delete(key);
          if (!request.isCurrent()) return;
          this.remoteQueued.set(key, {
            ...request,
            probed: false,
            attempt: attempt + 1,
            visibleOnly: true,
          });
          this.drainRemote();
        },
        31_000 * 2 ** attempt,
      ),
    );
  }

  private publish(portId: string, slot: ArtworkSlot, value: ArtworkDisplay) {
    this.publishKey(this.key(portId, slot), value);
  }

  private publishKey(key: string, value: ArtworkDisplay) {
    this.displaySequence++;
    this.entries.delete(key);
    this.entries.set(key, value);
    this.trim();
    this.listeners.get(key)?.forEach((listener) => listener());
  }

  /**
   * FIFO scheduler: reads for different ports overlap up to the local bound, while
   * one port's slots stay ordered. An exclusive mutation waits for every earlier task,
   * and no later task overtakes it.
   */
  private schedule<T>(lane: string | undefined, action: () => Promise<T>): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      this.scheduled.push({
        lane,
        start: () => Promise.resolve().then(action).then(resolve, reject),
      });
      this.pump();
    });
  }

  private serializeLocalThumbnail(action: () => Promise<void>) {
    const next = this.localThumbnailTail.then(action);
    this.localThumbnailTail = next.catch(() => undefined);
    return next;
  }

  private pump() {
    let index = 0;
    while (!this.exclusiveRunning && index < this.scheduled.length) {
      const task = this.scheduled[index]!;
      if (task.lane === undefined) {
        if (index > 0 || this.runningLanes.size > 0) return;
        this.scheduled.shift();
        this.exclusiveRunning = true;
        void task.start().finally(() => {
          this.exclusiveRunning = false;
          this.pump();
        });
        return;
      }
      if (this.runningLanes.size >= maximumConcurrentArtworkReads) return;
      if (this.runningLanes.has(task.lane)) {
        index += 1;
        continue;
      }
      const lane = task.lane;
      this.scheduled.splice(index, 1);
      this.runningLanes.add(lane);
      void task.start().finally(() => {
        this.runningLanes.delete(lane);
        this.pump();
      });
    }
  }

  private priorityRefreshPending = false;

  reprioritize() {
    if (this.priorityRefreshPending || !this.remoteQueued.size) return;
    this.priorityRefreshPending = true;
    queueMicrotask(() => {
      this.priorityRefreshPending = false;
      this.drainRemote();
    });
  }

  private drainRemote() {
    const queued = [...this.remoteQueued]
      .map(([key, request]) => ({ key, request, priority: request.priority?.() ?? 0 }))
      .sort((left, right) => right.priority - left.priority);
    for (const { key, request, priority } of queued) {
      if (this.remoteActive.has(key) || this.cacheActive.has(key)) continue;
      if (!request.isCurrent()) {
        this.remoteQueued.delete(key);
        continue;
      }
      if (!request.stillInterested() && !this.listeners.has(key)) {
        // A later visit must be able to load an abandoned request again.
        this.remoteQueued.delete(key);
        this.entries.delete(key);
        continue;
      }
      if (request.visibleOnly && priority === 0) continue;
      const cacheOnly = this.remoteActive.size >= maximumRemoteRequests;
      if (cacheOnly) {
        if (
          priority === 0 ||
          request.probed ||
          this.cacheActive.size >= maximumConcurrentArtworkReads
        )
          continue;
        request.probed = true;
      } else {
        this.remoteQueued.delete(key);
      }
      const active = cacheOnly ? this.cacheActive : this.remoteActive;
      active.add(key);
      void request
        .fetch(cacheOnly, request.attempt ?? 0)
        .then((finished) => {
          if (cacheOnly && finished !== "miss" && this.remoteQueued.get(key) === request)
            this.remoteQueued.delete(key);
          if (finished === "retry") this.scheduleRetry(key, request);
        })
        .finally(() => {
          active.delete(key);
          this.drainRemote();
        });
    }
  }

  private refreshQueuedInterest(
    key: string,
    stillInterested: () => boolean,
    priority?: ArtworkPriority,
  ) {
    const queued = this.remoteQueued.get(key);
    if (queued) {
      queued.stillInterested = stillInterested;
      if (priority) queued.priority = priority;
    }
    this.drainRemote();
  }

  private mediaKey(portId: string, media: CatalogMediaAsset) {
    return JSON.stringify([portId, "catalog-media-v2", media.role, media.id, media.sha256]);
  }

  readMedia(portId: string, media: CatalogMediaAsset): ArtworkDisplay {
    return this.entries.get(this.mediaKey(portId, media)) ?? empty;
  }

  subscribeMedia(portId: string, media: CatalogMediaAsset, listener: () => void) {
    return this.subscribeKey(this.mediaKey(portId, media), listener);
  }

  /** Catalog media shares the cover cache's visibility queue and bounded retained entries. */
  loadMedia(
    portId: string,
    media: CatalogMediaAsset,
    stillInterested: () => boolean,
    refresh = false,
    priority?: ArtworkPriority,
  ) {
    this.loadRemotePreview(
      this.mediaKey(portId, media),
      { media },
      media.sha256,
      0,
      (cacheOnly, cacheEpoch) =>
        desktopApi.catalogMediaThumbnail(
          portId,
          media.id,
          media.sha256,
          this.generation,
          ...cacheProbeArguments(cacheOnly, cacheEpoch),
        ),
      stillInterested,
      refresh,
      priority,
    );
  }

  companionKey(portId: string, primaryCacheId: string, sha256: string, revision: number) {
    return JSON.stringify([portId, "companion-cover", primaryCacheId, sha256, revision]);
  }

  collectionKey(portId: string, sha256: string, revision: number) {
    return JSON.stringify([portId, "collection-cover", sha256, revision]);
  }

  readCollection(key: string) {
    return this.entries.get(key) ?? empty;
  }

  subscribeCollection(key: string, listener: () => void) {
    return this.subscribeKey(key, listener);
  }

  loadCollectionCover(
    key: string,
    portId: string,
    sha256: string,
    revision: number,
    stillInterested: () => boolean,
    priority?: ArtworkPriority,
  ) {
    this.loadRemotePreview(
      key,
      {},
      sha256,
      revision,
      (cacheOnly, cacheEpoch) =>
        desktopApi.collectionCoverThumbnail(
          portId,
          sha256,
          revision,
          this.generation,
          ...cacheProbeArguments(cacheOnly, cacheEpoch),
        ),
      stillInterested,
      Boolean(this.entries.get(key)?.error),
      priority,
    );
  }

  readCompanion(key: string) {
    return this.entries.get(key) ?? empty;
  }

  subscribeCompanion(key: string, listener: () => void) {
    return this.subscribeKey(key, listener);
  }

  loadCompanion(
    key: string,
    portId: string,
    primaryCacheId: string,
    sha256: string,
    revision: number,
    stillInterested: () => boolean,
    priority?: ArtworkPriority,
  ) {
    this.loadRemotePreview(
      key,
      {},
      sha256,
      revision,
      (cacheOnly, cacheEpoch) =>
        desktopApi.companionCoverThumbnail(
          portId,
          primaryCacheId,
          sha256,
          revision,
          this.generation,
          ...cacheProbeArguments(cacheOnly, cacheEpoch),
        ),
      stillInterested,
      false,
      priority,
    );
  }

  private loadRemotePreview(
    key: string,
    details: Pick<ArtworkDisplay, "media">,
    sha256: string,
    revision: number,
    thumbnail: (cacheOnly: boolean, epoch?: string) => Promise<DesktopArtworkThumbnail>,
    stillInterested: () => boolean,
    refresh = false,
    priority?: ArtworkPriority,
  ) {
    if (!refresh && this.entries.has(key)) {
      this.refreshQueuedInterest(key, stillInterested, priority);
      return;
    }
    if (!stillInterested() && !this.listeners.has(key)) return;
    if (this.remoteActive.has(key) || this.cacheActive.has(key)) return;
    this.cancelRetry(key);
    let cacheEpoch: string | undefined;
    let requested: ArtworkDisplay = { ...this.entries.get(key), ...details, loading: true };
    const isCurrent = () => this.entries.get(key) === requested;
    this.publishKey(key, requested);
    this.remoteQueued.set(key, {
      isCurrent,
      stillInterested,
      priority,
      fetch: async (cacheOnly, attempt) => {
        try {
          const image = verifiedThumbnailUrl(
            await thumbnail(cacheOnly, cacheEpoch),
            sha256,
            revision,
          );
          if (!isCurrent()) return "done";
          this.publishKey(key, {
            ...details,
            image,
            loading: false,
            onImageError: () => {
              if (this.entries.get(key)?.image !== image) return;
              this.publishKey(key, {
                ...details,
                loading: false,
                error: "This catalog image cannot be displayed.",
              });
            },
          });
        } catch (error) {
          cacheEpoch = artworkErrorDetail(error, "artwork_cache_epoch") ?? cacheEpoch;
          if (cacheOnly && cacheEpoch && artworkErrorDetail(error, "artwork_download_required"))
            return "miss";
          if (!isCurrent()) return "done";
          if (artworkErrorDetail(error, "artwork_downloads_off")) {
            // The player turned artwork downloads off; show the placeholder quietly.
            requested = { ...details, loading: false };
            this.publishKey(key, requested);
            return "done";
          }
          const retry = artworkErrorDetail(error, "artwork_retry_after");
          requested = {
            ...(retry ? requested : details),
            retrying: Boolean(retry && attempt < 2 && priority?.()),
            loading: false,
            error: errorText(error),
          };
          this.publishKey(key, requested);
          if (retry) return "retry";
        }
        return "done";
      },
    });
    this.drainRemote();
  }

  private display(
    portId: string,
    slot: ArtworkSlot,
    state: ArtworkState,
    stillInterested: () => boolean,
    priority?: ArtworkPriority,
  ) {
    const key = this.key(portId, slot);
    this.remoteQueued.delete(key);
    this.cancelRetry(key);
    const previous = this.read(portId, slot);
    const sourceId = artworkSourceId(state.resolved_source);
    const previousId = artworkSourceId(previous.state?.resolved_source);
    const remote =
      state.resolved_source.kind === "igdb_cover" || state.resolved_source.kind === "catalog_media";
    const image =
      sourceId &&
      previousId === sourceId &&
      previous.state?.choice.revision === state.choice.revision
        ? previous.image
        : undefined;
    this.publish(portId, slot, {
      state,
      image,
      onImageError: image ? previous.onImageError : undefined,
      loading: Boolean(sourceId),
    });
    if (!sourceId) return;
    let cacheEpoch: string | undefined;
    const fetchThumbnail: QueuedThumbnail["fetch"] = async (cacheOnly, attempt) => {
      try {
        const thumbnail = await desktopApi.artworkThumbnail(
          portId,
          slot,
          state.choice.revision,
          this.generation,
          ...cacheProbeArguments(cacheOnly, cacheEpoch),
        );
        const image = thumbnailUrl(thumbnail, state);
        if (this.read(portId, slot).state !== state) return "done";
        const current = this.read(portId, slot);
        this.publish(portId, slot, {
          ...current,
          state,
          image,
          error: current.stale ? current.error : undefined,
          retrying: false,
          onImageError: () => {
            const current = this.read(portId, slot);
            if (current.state?.choice.revision !== state.choice.revision || current.image !== image)
              return;
            this.publish(portId, slot, {
              ...current,
              image: undefined,
              onImageError: undefined,
              error: remote
                ? "The catalog cover cannot be displayed right now."
                : "The selected image cannot be displayed. Your choice is retained.",
              loading: false,
            });
          },
          loading: false,
        });
      } catch (error) {
        cacheEpoch = artworkErrorDetail(error, "artwork_cache_epoch") ?? cacheEpoch;
        if (cacheOnly && cacheEpoch && artworkErrorDetail(error, "artwork_download_required"))
          return "miss";
        if (this.read(portId, slot).state !== state) return "done";
        const current = this.read(portId, slot);
        if (artworkErrorDetail(error, "artwork_downloads_off")) {
          // The player turned artwork downloads off; show the placeholder quietly.
          this.publish(portId, slot, { ...current, state, loading: false });
          return "done";
        }
        const retry = artworkErrorDetail(error, "artwork_retry_after");
        this.publish(portId, slot, {
          ...current,
          state,
          image: retry ? current.image : undefined,
          onImageError: retry ? current.onImageError : undefined,
          error: current.stale ? current.error : errorText(error),
          retrying: Boolean(retry && attempt < 2 && priority?.()),
          loading: false,
        });
        if (retry) return "retry";
      }
      return "done";
    };
    if (remote) {
      // Keep remote work separate from the local read lanes. Only current
      // viewport requests reach IPC; newer state replaces an undispatched one.
      this.remoteQueued.set(key, {
        isCurrent: () => this.entries.get(key)?.state === state,
        stillInterested,
        priority,
        fetch: fetchThumbnail,
      });
      this.drainRemote();
      return;
    }
    return this.serializeLocalThumbnail(async () => {
      if (this.read(portId, slot).state !== state) return;
      await fetchThumbnail(false, 0);
    });
  }

  private requireChoiceRevision(key: string, revision: number) {
    const minimum = Math.max(this.minimumChoiceRevisions.get(key) ?? 0, revision);
    this.minimumChoiceRevisions.set(key, minimum);
    return minimum;
  }

  private displayCommittedChoice(
    portId: string,
    slot: ArtworkSlot,
    state: ArtworkState,
    stillInterested: () => boolean,
  ) {
    const revision = this.requireChoiceRevision(this.key(portId, slot), state.choice.revision);
    // The committed choice is authoritative. A preview can load or fail independently.
    if (state.choice.revision === revision) void this.display(portId, slot, state, stillInterested);
    return state;
  }

  load(
    portId: string,
    slot: ArtworkSlot,
    refresh = false,
    stillInterested: () => boolean = () => true,
    priority?: ArtworkPriority,
  ): Promise<void> {
    const key = this.key(portId, slot);
    const pending = this.pending.get(key);
    if (pending)
      return pending.preview.then(() => {
        this.refreshQueuedInterest(key, stillInterested, priority);
        if (!this.entries.has(key) && (stillInterested() || this.listeners.has(key)))
          return this.load(portId, slot, refresh, stillInterested, priority);
      });
    if (!refresh && this.entries.has(key)) {
      this.refreshQueuedInterest(key, stillInterested, priority);
      return Promise.resolve();
    }
    let thumbnail: Promise<void> | undefined;
    const choice = this.schedule(portId, async () => {
      if (!stillInterested() && !this.listeners.has(key)) return;
      this.publish(portId, slot, {
        ...this.read(portId, slot),
        loading: true,
        error: undefined,
      });
      try {
        const state = await desktopApi.artwork(portId, slot, this.generation);
        if (!stillInterested() && !this.listeners.has(key)) {
          this.entries.delete(key);
          this.remoteQueued.delete(key);
          return;
        }
        if (state.choice.revision < (this.minimumChoiceRevisions.get(key) ?? 0)) {
          const previous = this.read(portId, slot);
          this.publish(portId, slot, {
            ...previous,
            loading: false,
            stale: Boolean(previous.state),
            error:
              "The latest artwork choice is not available yet. Refresh artwork to read it again.",
          });
          return;
        }
        if (this.minimumChoiceRevisions.has(key))
          this.requireChoiceRevision(key, state.choice.revision);
        thumbnail = this.display(portId, slot, state, stillInterested, priority) ?? undefined;
      } catch (error) {
        const previous = this.read(portId, slot);
        this.publish(portId, slot, {
          ...previous,
          error: errorText(error),
          stale: Boolean(previous.state),
          loading: false,
        });
      }
    });
    // The choice scheduler releases the lane before the independent image decode.
    const preview = choice.then(() => thumbnail);
    this.pending.set(key, { choice, preview });
    void choice.then(
      () => this.pending.delete(key),
      () => this.pending.delete(key),
    );
    return preview;
  }

  /**
   * After a SteamGridDB check removed, kept or listed again some images: every
   * shown slot that selects one is read again through the ordinary refresh, and
   * hidden entries are dropped so a later visit reads fresh state.
   */
  refreshAfterListingCheck(assetSha256s: ReadonlySet<string>) {
    for (const [key, value] of [...this.entries]) {
      const selected = value.state?.selection?.sha256;
      if (!selected || !assetSha256s.has(selected)) continue;
      const [portId, slot] = JSON.parse(key) as [string, ArtworkSlot];
      // A read already in flight may predate the check, so wait for it and read again.
      if (this.listeners.has(key)) void this.refreshAfterChange(portId, slot);
      else {
        this.entries.delete(key);
        this.remoteQueued.delete(key);
      }
    }
  }

  async refreshAfterChange(
    portId: string,
    slot: ArtworkSlot,
    stillInterested: () => boolean = () => true,
    committedRevision?: number,
  ): Promise<void> {
    if (!stillInterested()) return;
    const key = this.key(portId, slot);
    if (committedRevision !== undefined) {
      const displayedRevision = this.read(portId, slot).state?.choice.revision ?? -1;
      const revision = this.requireChoiceRevision(
        key,
        Math.max(displayedRevision, committedRevision),
      );
      if (displayedRevision < revision) this.publish(portId, slot, { loading: true });
    }
    // Discard any older reply already in flight before asking for fresh state.
    await this.pending.get(key)?.choice;
    if (stillInterested()) await this.load(portId, slot, true, stillInterested);
  }

  /** Chooses one SteamGridDB image through Core's shared ingestion path. */
  chooseSteamGridDb(
    portId: string,
    slot: ArtworkSlot,
    revision: number,
    gameId: number,
    candidateId: number,
    stillCurrent: () => boolean,
    ...framing: [framing?: ArtworkSelectionFraming]
  ) {
    return this.schedule(undefined, async () => {
      if (!stillCurrent() || this.read(portId, slot).stale) return undefined;
      const state = await desktopApi.chooseSteamGridDbArtwork(
        portId,
        slot,
        gameId,
        candidateId,
        revision,
        this.generation,
        ...framing,
      );
      return this.displayCommittedChoice(portId, slot, state, stillCurrent);
    });
  }

  change(
    portId: string,
    slot: ArtworkSlot,
    revision: number,
    path: string | null,
    stillCurrent: () => boolean,
    ...framing: [framing?: ArtworkSelectionFraming]
  ) {
    return this.schedule(undefined, async () => {
      if (!stillCurrent() || this.read(portId, slot).stale) return undefined;
      const state =
        path === null
          ? await desktopApi.resetArtwork(portId, slot, revision, this.generation)
          : await desktopApi.importArtwork(
              portId,
              slot,
              path,
              revision,
              this.generation,
              ...framing,
            );
      return this.displayCommittedChoice(portId, slot, state, stillCurrent);
    });
  }
  suppress(portId: string, slot: ArtworkSlot, revision: number, stillCurrent: () => boolean) {
    return this.setVisibility(portId, slot, revision, stillCurrent, "hide");
  }
  unhide(portId: string, slot: ArtworkSlot, revision: number, stillCurrent: () => boolean) {
    return this.setVisibility(portId, slot, revision, stillCurrent, "show");
  }
  private setVisibility(
    portId: string,
    slot: ArtworkSlot,
    revision: number,
    stillCurrent: () => boolean,
    visibility: "hide" | "show",
  ) {
    return this.schedule(undefined, async () => {
      if (!stillCurrent() || this.read(portId, slot).stale) return undefined;
      const state = await (
        visibility === "hide" ? desktopApi.suppressArtwork : desktopApi.unhideArtwork
      )(portId, slot, revision, this.generation);
      return this.displayCommittedChoice(portId, slot, state, stillCurrent);
    });
  }
  setBackgroundFraming(
    portId: string,
    revision: number,
    framing: ArtworkFraming | null,
    stillCurrent: () => boolean,
  ) {
    return this.schedule(undefined, async () => {
      if (!stillCurrent() || this.read(portId, "detail").stale) return undefined;
      const state = await desktopApi.setBackgroundArtworkFraming(
        portId,
        revision,
        this.generation,
        framing,
      );
      return this.displayCommittedChoice(portId, "detail", state, stillCurrent);
    });
  }
}
