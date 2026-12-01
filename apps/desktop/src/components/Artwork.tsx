import { cn } from "cn";
import { useAppTranslation } from "../localization";
import { gameIdentityLabel } from "../port-identity";
import { Tabs } from "@base-ui/react/tabs";
import styles from "./Artwork.module.css";
import {
  useEffect,
  useLayoutEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ComponentType,
  type RefObject,
} from "react";
import { Gamepad2 } from "lucide-react";
import {
  useArtwork,
  useArtworkVisibility,
  useCatalogArtworkKey,
  useCollectionCovers,
  useCoverCollection,
  usesAutomaticArtwork,
} from "../artwork";
import type { ArtworkCache, ArtworkDisplay, ArtworkPriority } from "../artwork-cache";
import { pickArtworkPath } from "../file-picker";
import { desktopApi } from "../api";
import type {
  ArtworkFraming,
  ArtworkSelectionPreview,
  ArtworkSlot,
  ArtworkState,
  DesktopError,
  PortDefinition,
  IgdbArtwork,
} from "../types";
import { errorText, formatBytes } from "../view-model";
import { Button } from "./ui/button";
import { controlFocus } from "./ui/control-style";
import { ExternalLink } from "./ExternalLink";
import { BackgroundFramingEditor } from "./BackgroundFramingEditor";
import type { BackgroundPreviewProps } from "../hero-media";
import { SteamGridDbPicker } from "./SteamGridDbPicker";
import { steamGridDbErrorText } from "../steamgriddb-error";
import type { SteamGridDbCandidate } from "../types";

export function ArtworkImage({
  port,
  slot = "cover",
  className = "",
  quietFallback = false,
}: {
  port: Pick<PortDefinition, "id">;
  slot?: ArtworkSlot;
  className?: string;
  quietFallback?: boolean;
}) {
  const { element, visible, priority } = useArtworkVisibility();
  const { display } = useArtwork(port.id, slot, visible, priority);
  return (
    <ArtworkFrame
      element={element}
      display={display}
      portId={slot === "cover" ? port.id : undefined}
      visible={visible}
      priority={priority}
      className={className}
      quietFallback={quietFallback}
    />
  );
}

export function artworkDisplayNotice(display: ReturnType<typeof useArtwork>["display"]) {
  return display.stale
    ? "Previously loaded artwork"
    : display.error || display.state?.availability === "unavailable"
      ? "Image unavailable"
      : undefined;
}

/** Allows an identity control to keep artwork feedback outside its visible label. */
export function ArtworkFrame({
  element,
  display,
  className = "",
  companion,
  portId,
  visible = true,
  priority,
  identityArtwork = false,
  quietFallback = false,
}: {
  element: RefObject<HTMLDivElement | null>;
  display: ReturnType<typeof useArtwork>["display"];
  className?: string;
  companion?: ReturnType<typeof useArtwork>["display"];
  portId?: string | undefined;
  visible?: boolean;
  priority?: ArtworkPriority;
  identityArtwork?: boolean;
  quietFallback?: boolean;
}) {
  const collection = useCollectionCovers(portId, display, visible, priority);
  const collectionImages = collection.filter((member) => member.image);
  const first = collectionImages[0] ?? display;
  const second = collectionImages.length === 2 ? collectionImages[1] : companion;
  const image = first.image;
  const tiled = collectionImages.length > 2;
  const paired = !tiled && image && second?.image && !display.stale;
  const fallback = display.state?.generated_fallback;
  const notice = artworkDisplayNotice(display);
  const palettes = [
    "[--art-color:var(--color-art-neutral)]",
    "[--art-color:var(--color-art-yellow)]",
    "[--art-color:var(--color-art-blue)]",
    "[--art-color:var(--color-art-indigo)]",
    "[--art-color:var(--color-art-green)]",
    "[--art-color:var(--color-art-red)]",
  ];
  return (
    <div
      ref={element}
      className={cn(
        "artwork-image",
        styles.image,
        className,
        identityArtwork || (quietFallback && !image)
          ? "[--art-color:var(--color-bg-subtle)]"
          : image
            ? "bg-transparent"
            : palettes[fallback?.palette_index ?? 0],
      )}
      data-artwork-port-id={portId}
      data-artwork-source={
        collectionImages.length
          ? "igdb_cover_collection"
          : image
            ? display.state?.resolved_source.kind
            : "generated_fallback"
      }
      aria-hidden="true"
    >
      {tiled ? (
        <span className={styles.collection} data-cover-collection>
          {collectionImages.map((member) => (
            <span className={styles.tile} key={member.image}>
              <img src={member.image} alt="" decoding="async" onError={member.onImageError} />
            </span>
          ))}
        </span>
      ) : paired ? (
        <span className={styles.pair} data-companion-cover>
          <span className={styles.half}>
            <img src={image} alt="" decoding="async" onError={first.onImageError} />
          </span>
          <span className={styles.half}>
            <img src={second.image} alt="" decoding="async" onError={second.onImageError} />
          </span>
        </span>
      ) : image ? (
        <img
          className={styles.asset}
          src={image}
          alt=""
          decoding="async"
          onError={first.onImageError}
        />
      ) : quietFallback ? (
        <span className="grid max-w-full justify-items-center gap-2 p-2 text-pc-muted-foreground">
          <Gamepad2 aria-hidden="true" className="size-6 max-w-full" />
        </span>
      ) : identityArtwork ? (
        <span className={styles.illustration} data-cover-illustration>
          <Gamepad2
            className={cn(styles.illustrationController, "size-[clamp(0.875rem,27cqi,3.25rem)]")}
          />
        </span>
      ) : (
        <span className={styles.initials}>{fallback?.initials ?? "PC"}</span>
      )}
      {image && (
        <span
          className={cn(styles.backdrop, paired && styles.pairBackdropStart)}
          style={{ backgroundImage: `url(${JSON.stringify(image)})` }}
        />
      )}
      {paired && (
        <span
          className={cn(styles.backdrop, styles.pairBackdropEnd)}
          style={{ backgroundImage: `url(${JSON.stringify(second.image)})` }}
        />
      )}
      {!identityArtwork && notice && (
        <small className="artwork-image-note absolute inset-x-0 bottom-0 z-2 bg-pc-scrim p-2 text-[length:var(--text-2xs)] leading-tight text-[var(--color-art-text)]">
          {notice}
        </small>
      )}
    </div>
  );
}

function DetailArtwork({ port }: { port: Pick<PortDefinition, "id"> }) {
  const { display } = useArtwork(port.id, "detail");
  if (!display.state?.selection) return null;
  return (
    <div className="detail-artwork my-5">
      <ArtworkImage
        port={port}
        slot="detail"
        className="wide-artwork aspect-video w-full rounded-pc-md"
      />
      {(display.state.reason || display.error) && (
        <p className="artwork-notice text-[length:var(--text-sm)] text-[var(--color-text-muted)]">
          {display.state.reason ??
            "The selected image cannot be displayed. Your choice is retained."}
        </p>
      )}
    </div>
  );
}

/** Every slot's player copy; a new slot must be described here to compile. */
const slotCopy: Record<ArtworkSlot, { label: string; description: string }> = {
  cover: { label: "Cover image", description: "Portrait cover · other shapes are letterboxed." },
  detail: { label: "Background", description: "Optional background for Overview and Continue." },
  landscape: {
    label: "Wide cover",
    description:
      "Optional wide cover. Steam uses it for the game's library capsule. Separate from the detail image.",
  },
  logo: { label: "Logo", description: "Shown with the game title in Overview and Continue." },
};

const artworkSlots = Object.keys(slotCopy) as ArtworkSlot[];

type ArtworkControlsProps = {
  port: BackgroundPreviewProps["port"];
  previewPort?: BackgroundPreviewProps["port"] | undefined;
  Preview: ComponentType<BackgroundPreviewProps>;
  previewActions?: Partial<Record<BackgroundPreviewProps["layout"], string>> | undefined;
  mediaContext?: BackgroundPreviewProps["mediaContext"];
};

export function ArtworkControls(props: ArtworkControlsProps) {
  const { t } = useAppTranslation("detail");
  const { t: common } = useAppTranslation("common");
  const sheet = useRef<HTMLDialogElement>(null);
  const latestOpening = useRef(0);
  const id = useId();
  const [opening, setOpening] = useState<number>();
  const identity = props.previewPort?.id === props.port.id ? props.previewPort : props.port;
  return (
    <div className="artwork-controls">
      <Button
        type="button"
        data-focusable
        data-artwork-editor-trigger
        aria-haspopup="dialog"
        aria-controls={id}
        variant="outline"
        onClick={(event) => {
          const target = sheet.current;
          if (!target || target.open) return;
          event.currentTarget.focus({ preventScroll: true });
          target.showModal();
          latestOpening.current += 1;
          setOpening(latestOpening.current);
        }}
      >
        {t("actions.artwork")}
      </Button>
      <dialog
        ref={sheet}
        id={id}
        data-portcove-native-modal
        className={cn(styles.sheet, "artwork-sheet")}
        aria-labelledby={`${id}-title`}
        aria-describedby={`${id}-identity ${id}-scope`}
        onClose={(event) => {
          if (!event.currentTarget.open) setOpening(undefined);
        }}
      >
        <header className={styles.sheetHeader}>
          <div className="min-w-0 wrap-anywhere">
            <h2 id={`${id}-title`} className="m-0 text-xl font-semibold">
              {t("actions.artwork")}
            </h2>
            <p id={`${id}-identity`} className="m-0 text-sm text-pc-muted-foreground">
              {gameIdentityLabel(identity)}
            </p>
            <p id={`${id}-scope`} className="m-0 text-sm text-pc-muted-foreground">
              {t("artwork.scopeCurrentPort")}
            </p>
          </div>
          <form method="dialog" className="m-0">
            <Button type="submit" data-focusable data-artwork-editor-close variant="outline">
              {common("close")}
            </Button>
          </form>
        </header>
        {opening !== undefined && (
          <div className={styles.sheetBody}>
            <ArtworkSheetContents
              key={opening}
              {...props}
              isCurrentOpening={() =>
                latestOpening.current === opening && sheet.current?.open === true
              }
            />
          </div>
        )}
      </dialog>
    </div>
  );
}

function ArtworkSheetContents({
  port,
  previewPort,
  Preview,
  previewActions,
  mediaContext,
  isCurrentOpening,
}: ArtworkControlsProps & { isCurrentOpening: () => boolean }) {
  const [selected, setSelected] = useState<ArtworkSlot>("cover");
  const [visited, setVisited] = useState<ArtworkSlot[]>(["cover"]);
  return (
    <Tabs.Root
      value={selected}
      onValueChange={(value) => {
        const next = artworkSlots.find((slot) => value === slot);
        if (!next) return;
        setSelected(next);
        setVisited((current) => (current.includes(next) ? current : [...current, next]));
      }}
      className="artwork-slots @container/artwork grid min-w-0 gap-5"
    >
      <Tabs.List
        activateOnFocus={false}
        aria-label="Artwork slot"
        className="grid min-w-0 grid-cols-2 gap-x-2 gap-y-1 p-1 @min-[26rem]/artwork:flex @min-[26rem]/artwork:flex-wrap"
      >
        {artworkSlots.map((slot) => (
          <Tabs.Tab
            key={slot}
            value={slot}
            type="button"
            data-focusable
            className={`${controlFocus} hover:bg-pc-subtle min-w-0 border-b-2 border-transparent px-3 py-2 text-sm font-semibold wrap-anywhere text-pc-muted-foreground data-active:border-current data-active:text-pc-selection-foreground`}
          >
            {slotCopy[slot].label}
          </Tabs.Tab>
        ))}
      </Tabs.List>
      {artworkSlots.map((slot) => (
        <Tabs.Panel
          key={slot}
          value={slot}
          keepMounted
          className="min-w-0"
          hidden={selected !== slot}
          inert={selected !== slot}
        >
          {visited.includes(slot) && (
            <ArtworkSlotControl
              port={port}
              previewPort={previewPort?.id === port.id ? previewPort : port}
              slot={slot}
              active={selected === slot}
              Preview={Preview}
              previewActions={previewActions}
              mediaContext={mediaContext}
              isCurrentOpening={isCurrentOpening}
            />
          )}
        </Tabs.Panel>
      ))}
      <DetailArtwork port={port} />
    </Tabs.Root>
  );
}

type ArtworkReviewTarget = {
  portId: string;
  owner: ArtworkCache;
  revision: number;
};

type ArtworkVisibilityReview = ArtworkReviewTarget & { action: "hide" | "show" | "automatic" };

type ArtworkImageReview = ArtworkReviewTarget & {
  originalSha256: string;
  previewChanged?: boolean;
  preserveFocus?: boolean;
  image: string;
  framing: ArtworkFraming | null;
  source:
    | { kind: "selected" }
    | { kind: "local"; path: string }
    | {
        kind: "provider";
        gameId: number;
        candidate: SteamGridDbCandidate;
        trigger: HTMLButtonElement | null;
      };
};

function saveReviewedArtwork(
  review: ArtworkImageReview,
  slot: ArtworkSlot,
  framing: ArtworkFraming | null,
  stillCurrent: () => boolean,
) {
  const { owner, portId, revision, source } = review;
  const edit = { preview_sha256: review.originalSha256, framing };
  switch (source.kind) {
    case "local":
      return owner.change(portId, slot, revision, source.path, stillCurrent, edit);
    case "provider":
      return owner.chooseSteamGridDb(
        portId,
        slot,
        revision,
        source.gameId,
        source.candidate.id,
        stillCurrent,
        edit,
      );
    case "selected":
      return owner.setBackgroundFraming(portId, revision, framing, stillCurrent);
  }
}

function artworkSavedMessage(slot: ArtworkSlot, source: ArtworkImageReview["source"]) {
  if (slot === "detail") return "Background saved.";
  if (source.kind === "provider")
    return `SteamGridDB image chosen. Image by ${source.candidate.author.name}; Portcove keeps a local copy.`;
  return "Local image selected.";
}

function artworkDraftFocusTarget(
  source: ArtworkImageReview["source"],
  slot: ArtworkSlot,
  cancelled: boolean,
  {
    frame,
    find,
    picker,
  }: {
    frame: HTMLButtonElement | null;
    find: HTMLButtonElement | null;
    picker: HTMLButtonElement | null;
  },
) {
  if (source.kind === "selected") return frame;
  if (source.kind === "local") return picker;
  if (cancelled && source.trigger?.isConnected) return source.trigger;
  return slot === "detail" ? find : picker;
}

type ArtworkFocusIdentity = {
  generation: number | undefined;
  portId: string;
  originalGameId: string | undefined;
};

type ArtworkFocusRequest = ArtworkFocusIdentity & {
  target: HTMLButtonElement | null;
  from: Element | null;
  lastTarget?: HTMLButtonElement;
};

function canReturnArtworkFocus(
  request: ArtworkFocusRequest,
  identity: ArtworkFocusIdentity,
  dialog: HTMLDialogElement | null | undefined,
  focused: Element | null,
) {
  if (
    request.generation !== identity.generation ||
    request.portId !== identity.portId ||
    request.originalGameId !== identity.originalGameId
  ) {
    return false;
  }
  return (
    focused === null ||
    focused === document.body ||
    focused === dialog ||
    focused === request.from ||
    focused === request.lastTarget
  );
}

function availableArtworkAction(button: HTMLButtonElement | null) {
  return button?.isConnected && !button.disabled && !button.closest("[hidden], [inert]")
    ? button
    : null;
}

const visibilityReviewCopy = {
  hide: "artwork.reviewHide",
  show: "artwork.reviewShow",
  automatic: "artwork.reviewAutomatic",
} as const;

function ArtworkVisibilityReviewForm({
  action,
  heading,
  cancelButton,
  pending,
  stale,
  apply,
  cancel,
}: {
  action: ArtworkVisibilityReview["action"];
  heading: RefObject<HTMLHeadingElement | null>;
  cancelButton: RefObject<HTMLButtonElement | null>;
  pending: boolean;
  stale: boolean;
  apply: () => void;
  cancel: () => void;
}) {
  const { t } = useAppTranslation("detail");
  const id = useId();
  return (
    <form
      aria-labelledby={id}
      className="mt-4 grid gap-3 border-t border-pc-border pt-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (!pending && !stale) apply();
      }}
    >
      <h4
        id={id}
        aria-describedby={`${id}-action`}
        ref={heading}
        tabIndex={-1}
        className="m-0 font-semibold"
      >
        {t("artwork.reviewChange")}
      </h4>
      <p id={`${id}-action`} className="m-0">
        {t(visibilityReviewCopy[action])}
      </p>
      {!pending && stale && (
        <p role="status" className="m-0 text-pc-warning-foreground">
          {t("artwork.reviewStale")}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <Button
          type="submit"
          data-focusable
          variant="primary"
          disabled={pending || stale}
          focusableWhenDisabled={pending}
          aria-busy={pending}
        >
          {t("artwork.apply")}
        </Button>
        <Button
          ref={cancelButton}
          type="button"
          data-focusable
          variant="outline"
          disabled={pending}
          onClick={cancel}
        >
          {t("artwork.cancel")}
        </Button>
      </div>
    </form>
  );
}

function ArtworkSlotPreview({
  slot,
  display,
  hidden,
}: {
  slot: ArtworkSlot;
  display: ArtworkDisplay;
  hidden: boolean;
}) {
  const selection = display.state?.selection;
  const notWide =
    !hidden &&
    (slot === "detail" || slot === "landscape") &&
    selection != null &&
    selection.width <= selection.height;
  return (
    <>
      {hidden && (
        <p className="artwork-notice text-[length:var(--text-sm)] text-[var(--color-text-muted)]">
          {selection
            ? "Hidden for this port. Show artwork to bring back your choice."
            : "Hidden for this port. Show artwork to use the default again."}
        </p>
      )}
      {(slot === "logo" || slot === "landscape") && display.image && (
        <div className="bg-pc-subtle my-4 grid min-h-20 place-items-center rounded-pc-sm p-3">
          <img
            key={display.image}
            src={display.image}
            alt={slot === "logo" ? "Selected logo preview" : "Landscape cover preview"}
            className="max-h-28 max-w-full object-contain"
            onError={() => display.onImageError?.()}
          />
        </div>
      )}
      {notWide && (
        <p className="artwork-notice text-[length:var(--text-sm)] text-[var(--color-text-muted)]">
          This image is not wider than tall, so it is not offered where a wide image is needed, such
          as Steam.
        </p>
      )}
    </>
  );
}

function ArtworkSlotFeedback({
  display,
  pending,
  message,
  error,
  collectionCovers,
  hasCollectionImage,
}: {
  display: ArtworkDisplay;
  pending: boolean;
  message: string | undefined;
  error: string | undefined;
  collectionCovers: readonly IgdbArtwork[] | undefined;
  hasCollectionImage: boolean;
}) {
  return (
    <>
      <p className="artwork-notice text-[length:var(--text-sm)] text-[var(--color-text-muted)]">
        Static PNG or JPEG, up to 16 MiB. Portcove keeps a local copy.
      </p>
      {display.state?.reason && (
        <p className="artwork-notice text-[length:var(--text-sm)] text-[var(--color-text-muted)]">
          {display.state.reason}
        </p>
      )}
      <p role="status">
        {pending ? "Updating artwork…" : (message ?? (display.loading ? "Loading artwork…" : ""))}
      </p>
      {display.stale && (
        <p role="status">Showing previously loaded artwork. Refresh to check the current choice.</p>
      )}
      {(error || display.error) && <p role="alert">{error ?? display.error}</p>}
      <details className="artwork-source">
        <summary className="disclosure-pad-3 cursor-pointer" data-focusable>
          View source / author information
        </summary>
        <ArtworkSource
          state={display.state}
          collectionCovers={collectionCovers}
          renderedSource={
            hasCollectionImage
              ? "igdb_cover_collection"
              : display.image
                ? display.state?.resolved_source.kind
                : "generated_fallback"
          }
        />
      </details>
    </>
  );
}

function useArtworkActionFocus({
  slotPanel,
  pickerButton,
  refreshButton,
  active,
  cache,
  display,
  draft,
  pending,
  isCurrentOpening,
  portId,
  originalGameId,
  visibilityReview,
}: {
  slotPanel: RefObject<HTMLElement | null>;
  pickerButton: RefObject<HTMLButtonElement | null>;
  refreshButton: RefObject<HTMLButtonElement | null>;
  active: boolean;
  cache: ArtworkCache | undefined;
  display: ArtworkDisplay;
  draft: ArtworkImageReview | undefined;
  pending: boolean;
  isCurrentOpening: () => boolean;
  portId: string;
  originalGameId: string | undefined;
  visibilityReview: ArtworkVisibilityReview | undefined;
}) {
  const returnFocus = useRef<ArtworkFocusRequest | null>(null);
  useEffect(() => {
    const dialog = slotPanel.current?.closest("dialog");
    if (!active || !dialog) return;
    const releaseFocus = (event: FocusEvent) => {
      const target = returnFocus.current?.lastTarget;
      if (target && event.target !== target && event.target !== dialog) returnFocus.current = null;
    };
    dialog.addEventListener("focusin", releaseFocus);
    return () => dialog.removeEventListener("focusin", releaseFocus);
  }, [active, slotPanel]);
  useEffect(() => {
    const request = returnFocus.current;
    if (!request || pending) return;
    const panel = slotPanel.current;
    const dialog = panel?.closest("dialog");
    const focused = document.activeElement;
    const identity = { generation: cache?.generation, portId: portId, originalGameId };
    if (
      !isCurrentOpening() ||
      !active ||
      !panel ||
      panel.closest("[hidden], [inert]") ||
      !canReturnArtworkFocus(request, identity, dialog, focused)
    ) {
      returnFocus.current = null;
      return;
    }
    const primary =
      availableArtworkAction(request.target) ?? availableArtworkAction(pickerButton.current);
    if (primary) {
      // A follow-up read may disable the same control and the WebView may drop
      // its focus. Keep this request while the player stays at that control.
      request.lastTarget = primary;
      if (focused !== primary) primary.focus();
      return;
    }
    // A same-library cache can change while the committed choice is being read.
    // Keep the request until the current role's action becomes available.
    if (display.loading || (!display.state && !display.error)) return;
    const focus =
      availableArtworkAction(refreshButton.current) ??
      dialog?.querySelector<HTMLElement>("[data-artwork-editor-close]");
    returnFocus.current = null;
    focus?.focus();
  }, [
    active,
    cache,
    display,
    draft,
    isCurrentOpening,
    originalGameId,
    pending,
    portId,
    visibilityReview,
    slotPanel,
    pickerButton,
    refreshButton,
  ]);

  const queueReturnFocus = (
    target: HTMLButtonElement | null,
    owner = cache,
    from = document.activeElement,
  ) => {
    returnFocus.current = {
      target,
      from,
      generation: owner?.generation,
      portId: portId,
      originalGameId,
    };
  };

  const clearReturnFocus = () => {
    returnFocus.current = null;
  };
  return { clearReturnFocus, queueReturnFocus };
}

function ArtworkDraftReview({
  draft,
  slot,
  label,
  previewPort,
  Preview,
  previewActions,
  mediaContext,
  pending,
  stale,
  apply,
  cancel,
}: {
  draft: ArtworkImageReview;
  slot: ArtworkSlot;
  label: string;
  previewPort: BackgroundPreviewProps["port"];
  Preview: ComponentType<BackgroundPreviewProps>;
  previewActions?: Partial<Record<BackgroundPreviewProps["layout"], string>> | undefined;
  mediaContext?: BackgroundPreviewProps["mediaContext"];
  pending: boolean;
  stale: boolean;
  apply: (framing: ArtworkFraming | null) => void;
  cancel: () => void;
}) {
  const { t } = useAppTranslation("detail");
  const sourceLabel =
    draft.source.kind === "provider"
      ? t("artwork.reviewProviderImage", { author: draft.source.candidate.author.name })
      : undefined;
  return slot === "detail" ? (
    <BackgroundFramingEditor
      image={draft.image}
      port={previewPort}
      Preview={Preview}
      previewActions={previewActions}
      mediaContext={mediaContext}
      sourceLabel={sourceLabel}
      initialFraming={draft.framing}
      focusHeading={!draft.preserveFocus}
      pending={pending}
      stale={Boolean(draft.previewChanged) || stale}
      onApply={apply}
      onCancel={cancel}
    />
  ) : (
    <ImageSelectionReview
      key={draft.originalSha256}
      label={label}
      image={draft.image}
      sourceLabel={sourceLabel ?? t("artwork.reviewLocalImage")}
      focusHeading={!draft.preserveFocus}
      pending={pending}
      stale={stale}
      previewChanged={Boolean(draft.previewChanged)}
      onApply={() => apply(null)}
      onCancel={cancel}
    />
  );
}

type ArtworkSlotActionRefs = {
  pickerButton: RefObject<HTMLButtonElement | null>;
  resetButton: RefObject<HTMLButtonElement | null>;
  hideButton: RefObject<HTMLButtonElement | null>;
  findButton: RefObject<HTMLButtonElement | null>;
  frameButton: RefObject<HTMLButtonElement | null>;
  refreshButton: RefObject<HTMLButtonElement | null>;
};

function ArtworkSlotActions({
  controls,
  slot,
  display,
  canChange,
  hidden,
  pending,
  hasReview,
  findOpen,
  chooseLocal,
  stageVisibility,
  toggleFind,
  editBackground,
  refresh,
}: {
  controls: ArtworkSlotActionRefs;
  slot: ArtworkSlot;
  display: ArtworkDisplay;
  canChange: boolean;
  hidden: boolean;
  pending: boolean;
  hasReview: boolean;
  findOpen: boolean;
  chooseLocal: () => Promise<void>;
  stageVisibility: (action: ArtworkVisibilityReview["action"]) => void;
  toggleFind: () => void;
  editBackground: () => void;
  refresh: () => void;
}) {
  const { pickerButton, resetButton, hideButton, findButton, frameButton, refreshButton } =
    controls;
  return (
    <div className="artwork-actions flex flex-wrap gap-3">
      <Button
        ref={pickerButton}
        data-focusable
        variant="outline"
        disabled={!canChange}
        onClick={() => void chooseLocal()}
      >
        Choose local image
      </Button>
      <Button
        ref={resetButton}
        data-focusable
        variant="outline"
        disabled={!canChange || usesAutomaticArtwork(display.state)}
        onClick={() => stageVisibility("automatic")}
      >
        Use automatic
      </Button>
      <Button
        ref={hideButton}
        data-focusable
        variant="outline"
        disabled={!canChange}
        onClick={() => stageVisibility(hidden ? "show" : "hide")}
      >
        {hidden ? "Show artwork" : "Hide artwork"}
      </Button>
      <Button
        ref={findButton}
        data-focusable
        variant="outline"
        aria-expanded={findOpen && !hasReview}
        disabled={!canChange}
        onClick={toggleFind}
      >
        Find on SteamGridDB
      </Button>
      {slot === "detail" &&
        display.state?.resolved_source.kind === "local_import" &&
        display.image && (
          <Button
            ref={frameButton}
            data-focusable
            variant="outline"
            disabled={!canChange}
            onClick={editBackground}
          >
            Adjust framing
          </Button>
        )}
      <Button
        ref={refreshButton}
        data-focusable
        variant="outline"
        disabled={pending || hasReview || display.loading}
        onClick={refresh}
      >
        Refresh artwork
      </Button>
    </div>
  );
}

function useArtworkSlotIdentity(
  cache: ArtworkCache | undefined,
  portId: string,
  originalGameId: string | null | undefined,
  slot: ArtworkSlot,
  isCurrentOpening: () => boolean,
) {
  const mounted = useRef(false);
  const catalogArtworkKey = useCatalogArtworkKey(portId);
  // A native picker may outlive a refresh elsewhere in the catalog. An edit to
  // the selected listing retires that picker even if the old mapping returns.
  const pickerScope = useMemo(
    () => ({ catalogArtworkKey, originalGameId }),
    [catalogArtworkKey, originalGameId],
  );
  const currentIdentity = useRef({ cache, portId, originalGameId, slot, pickerScope });
  useLayoutEffect(() => {
    currentIdentity.current = { cache, portId, originalGameId, slot, pickerScope };
  }, [cache, portId, originalGameId, slot, pickerScope]);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const stillInView = () =>
    mounted.current &&
    isCurrentOpening() &&
    currentIdentity.current.portId === portId &&
    currentIdentity.current.slot === slot &&
    currentIdentity.current.cache?.generation === cache?.generation;
  const stillCurrent = () => stillInView() && currentIdentity.current.cache === cache;
  const stillPicking = () => stillInView() && currentIdentity.current.pickerScope === pickerScope;
  const refreshCurrent = async (committedRevision?: number) => {
    const current = currentIdentity.current.cache;
    if (!stillInView() || !current) return;
    await current.refreshAfterChange(
      portId,
      slot,
      () => stillInView() && currentIdentity.current.cache === current,
      committedRevision,
    );
  };
  return { mounted, currentIdentity, stillInView, stillCurrent, stillPicking, refreshCurrent };
}

function ArtworkSlotControl({
  port,
  previewPort,
  slot,
  active,
  Preview,
  previewActions,
  mediaContext,
  isCurrentOpening,
}: {
  port: BackgroundPreviewProps["port"];
  previewPort: BackgroundPreviewProps["port"];
  isCurrentOpening: () => boolean;
  slot: ArtworkSlot;
  active: boolean;
  Preview: ComponentType<BackgroundPreviewProps>;
  previewActions?: Partial<Record<BackgroundPreviewProps["layout"], string>> | undefined;
  mediaContext?: BackgroundPreviewProps["mediaContext"];
}) {
  const [findOpen, setFindOpen] = useState(false);
  const [draft, setDraft] = useState<ArtworkImageReview>();
  const [visibilityReview, setVisibilityReview] = useState<ArtworkVisibilityReview>();
  const visibilityHeading = useRef<HTMLHeadingElement>(null);
  const visibilityCancel = useRef<HTMLButtonElement>(null);
  const slotPanel = useRef<HTMLElement>(null);
  const refreshButton = useRef<HTMLButtonElement>(null);
  const frameButton = useRef<HTMLButtonElement>(null);
  const findButton = useRef<HTMLButtonElement>(null);
  const { cache, display } = useArtwork(port.id, slot);
  const collectionCovers = useCoverCollection(port.id);
  const collection = useCollectionCovers(slot === "cover" ? port.id : undefined, display, true);
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState<string>();
  const [error, setError] = useState<string>();
  const busy = useRef(false);
  const pickerButton = useRef<HTMLButtonElement>(null);
  const resetButton = useRef<HTMLButtonElement>(null);
  const hideButton = useRef<HTMLButtonElement>(null);
  const originalGameId = port.presentation?.original_game?.id;
  const { mounted, currentIdentity, stillInView, stillCurrent, stillPicking, refreshCurrent } =
    useArtworkSlotIdentity(cache, port.id, originalGameId, slot, isCurrentOpening);
  useLayoutEffect(() => {
    if (visibilityReview) visibilityHeading.current?.focus();
  }, [visibilityReview]);
  const { clearReturnFocus, queueReturnFocus } = useArtworkActionFocus({
    slotPanel,
    pickerButton,
    refreshButton,
    active,
    cache,
    display,
    draft,
    pending,
    isCurrentOpening,
    portId: port.id,
    originalGameId,
    visibilityReview,
  });

  const focusDraftTrigger = (
    review: ArtworkImageReview,
    cancelled = false,
    owner = cache,
    from = document.activeElement,
  ) => {
    const target = artworkDraftFocusTarget(review.source, slot, cancelled, {
      frame: frameButton.current,
      find: findButton.current,
      picker: pickerButton.current,
    });
    queueReturnFocus(target, owner, from);
  };
  const draftIsCurrent = (review: ArtworkReviewTarget) =>
    review.portId === port.id &&
    review.owner === cache &&
    review.revision === display.state?.choice.revision &&
    !display.stale;

  const stageImage = (
    source: ArtworkImageReview["source"],
    revision: number,
    preview: ArtworkSelectionPreview,
    preserveFocus = false,
  ) => {
    const owner = currentIdentity.current.cache;
    if (!owner || !stillInView() || currentIdentity.current.originalGameId !== originalGameId)
      return false;
    const choice = display.state?.choice;
    setDraft({
      portId: port.id,
      owner,
      revision,
      originalSha256: preview.original_sha256,
      preserveFocus,
      image: `data:image/png;base64,${preview.png_base64}`,
      framing:
        choice && choice.asset_sha256 === preview.original_sha256 ? (choice.framing ?? null) : null,
      source,
    });
    return true;
  };

  const finishChange = (
    target: HTMLButtonElement | null,
    from: Element | null,
    restoreFocus = true,
    owner = cache,
  ) => {
    busy.current = false;
    if (!mounted.current) return;
    if (restoreFocus && stillInView() && currentIdentity.current.cache === owner)
      queueReturnFocus(target, owner, from);
    setPending(false);
  };

  const chooseLocal = async () => {
    if (!cache || !display.state || busy.current) return;
    const revision = display.state.choice.revision;
    const initiator = document.activeElement;
    let staged = false;
    busy.current = true;
    clearReturnFocus();
    setPending(true);
    setMessage(undefined);
    setError(undefined);
    try {
      const path = await pickArtworkPath();
      if (!stillPicking() || !path) return;
      const preview = await desktopApi.previewLocalArtwork(port.id, path, cache.generation);
      // Keep the completed preview across a cache refresh. Apply still needs the
      // original revision from the current cache, and review respects moved focus.
      const focused = document.activeElement;
      const preserveFocus = Boolean(
        !stillCurrent() &&
        focused?.isConnected &&
        focused !== document.body &&
        focused !== initiator,
      );
      staged = stageImage({ kind: "local", path }, revision, preview, preserveFocus);
    } catch (value) {
      if (stillPicking()) setError(errorText(value));
    } finally {
      finishChange(
        pickerButton.current,
        initiator,
        !staged && stillPicking(),
        currentIdentity.current.cache,
      );
    }
  };

  const visibilityTrigger = (action: ArtworkVisibilityReview["action"]) =>
    action === "automatic" ? resetButton.current : hideButton.current;

  const stageVisibility = (action: ArtworkVisibilityReview["action"]) => {
    if (!canChange || !cache || !display.state || !stillCurrent() || busy.current) return;
    setError(undefined);
    setMessage(undefined);
    setVisibilityReview({
      action,
      portId: port.id,
      owner: cache,
      revision: display.state.choice.revision,
    });
  };

  const applyVisibility = async (review: ArtworkVisibilityReview) => {
    if (!cache || busy.current || !stillCurrent() || !draftIsCurrent(review)) return;
    const initiator = document.activeElement;
    let focusOwner = cache;
    let focusTarget = visibilityCancel.current;
    busy.current = true;
    clearReturnFocus();
    setPending(true);
    setError(undefined);
    try {
      const result =
        review.action === "hide"
          ? await cache.suppress(port.id, slot, review.revision, stillCurrent)
          : review.action === "show"
            ? await cache.unhide(port.id, slot, review.revision, stillCurrent)
            : await cache.change(port.id, slot, review.revision, null, stillCurrent);
      if (!stillInView()) return;
      if (!result) {
        if (currentIdentity.current.cache !== cache) {
          focusOwner = currentIdentity.current.cache ?? cache;
          focusTarget = visibilityTrigger(review.action);
          setVisibilityReview(undefined);
        }
        return;
      }
      if (currentIdentity.current.cache !== cache) void refreshCurrent(result.choice.revision);
      if (!stillInView()) return;
      focusOwner = currentIdentity.current.cache ?? cache;
      // The visibility toggle stays enabled after every outcome and keeps the player's place.
      focusTarget = hideButton.current;
      setVisibilityReview(undefined);
      setMessage(
        review.action === "hide"
          ? "Artwork hidden for this port."
          : review.action === "show"
            ? "Artwork shown again."
            : "Automatic artwork restored.",
      );
    } catch (value) {
      if (stillInView()) {
        setError(errorText(value));
        await refreshCurrent();
        focusOwner = currentIdentity.current.cache ?? cache;
      }
    } finally {
      finishChange(focusTarget, initiator, true, focusOwner);
    }
  };

  const chooseSteamGridDb = async (gameId: number, candidate: SteamGridDbCandidate) => {
    if (!cache || !display.state || busy.current) return;
    const revision = display.state.choice.revision;
    let staged = false;
    const initiator = document.activeElement;
    const trigger = initiator instanceof HTMLButtonElement ? initiator : null;
    busy.current = true;
    clearReturnFocus();
    setPending(true);
    setMessage(undefined);
    setError(undefined);
    try {
      const preview = await desktopApi.previewSteamGridDbArtwork(
        port.id,
        slot,
        gameId,
        candidate.id,
        cache.generation,
      );
      if (!stillCurrent()) return;
      staged = stageImage({ kind: "provider", gameId, candidate, trigger }, revision, preview);
    } catch (value) {
      if (stillCurrent()) setError(steamGridDbErrorText(value));
    } finally {
      finishChange(trigger?.isConnected ? trigger : findButton.current, initiator, !staged);
    }
  };

  const editBackground = () => {
    if (!cache || !display.image || !display.state || !stillCurrent()) return;
    const choice = display.state.choice;
    if (!choice.asset_sha256 || display.state.resolved_source.kind !== "local_import") return;
    setError(undefined);
    setMessage(undefined);
    setDraft({
      portId: port.id,
      owner: cache,
      revision: choice.revision,
      originalSha256: choice.asset_sha256,
      image: display.image,
      framing: choice.framing ?? null,
      source: { kind: "selected" },
    });
  };

  const applyImage = async (review: ArtworkImageReview, framing: ArtworkFraming | null) => {
    if (
      !cache ||
      !stillCurrent() ||
      !draftIsCurrent(review) ||
      review.previewChanged ||
      busy.current
    )
      return;
    const initiator = document.activeElement;
    busy.current = true;
    clearReturnFocus();
    setPending(true);
    setError(undefined);
    try {
      const source = review.source;
      const result = await saveReviewedArtwork(review, slot, framing, stillCurrent);
      if (!stillInView()) return;
      if (!result) {
        if (currentIdentity.current.cache !== cache) {
          focusDraftTrigger(review, true, currentIdentity.current.cache, initiator);
          setDraft(undefined);
        }
        return;
      }
      if (currentIdentity.current.cache !== cache) void refreshCurrent(result.choice.revision);
      if (!stillInView()) return;
      focusDraftTrigger(review, false, currentIdentity.current.cache, initiator);
      setDraft(undefined);
      setFindOpen(false);
      setMessage(artworkSavedMessage(slot, source));
    } catch (value) {
      if (!stillInView()) return;
      const failure = value as Partial<DesktopError> | null | undefined;
      if (failure?.code === "conflict" && failure.details?.artwork_preview_changed === "true") {
        setDraft({ ...review, previewChanged: true });
        return;
      }
      setError(review.source.kind === "provider" ? steamGridDbErrorText(value) : errorText(value));
      await refreshCurrent();
    } finally {
      busy.current = false;
      if (mounted.current) setPending(false);
    }
  };

  const cancelImageReview = () => {
    if (!draft) return;
    focusDraftTrigger(draft, true);
    setError(undefined);
    setDraft(undefined);
  };

  const { label, description } = slotCopy[slot];
  const hidden = display.state?.choice.suppressed === true;
  const hasReview = Boolean(draft || visibilityReview);
  const choiceUnavailable = pending || !display.state || Boolean(display.stale);
  const canChange = !choiceUnavailable && !hasReview;
  return (
    <section
      ref={slotPanel}
      className="artwork-slot min-w-0 rounded-pc-md border border-[var(--color-border)] p-4"
      aria-label={label}
      aria-busy={pending}
    >
      <h3 className="m-0">{label}</h3>
      <p>{description}</p>
      <ArtworkSlotPreview slot={slot} display={display} hidden={hidden} />
      <ArtworkSlotActions
        controls={{ pickerButton, resetButton, hideButton, findButton, frameButton, refreshButton }}
        slot={slot}
        display={display}
        canChange={canChange}
        hidden={hidden}
        pending={pending}
        hasReview={hasReview}
        findOpen={findOpen}
        chooseLocal={chooseLocal}
        stageVisibility={stageVisibility}
        toggleFind={() => setFindOpen((open) => !open)}
        editBackground={editBackground}
        refresh={() => void cache?.load(port.id, slot, true)}
      />
      {visibilityReview && (
        <ArtworkVisibilityReviewForm
          action={visibilityReview.action}
          heading={visibilityHeading}
          cancelButton={visibilityCancel}
          pending={pending}
          stale={!draftIsCurrent(visibilityReview)}
          apply={() => void applyVisibility(visibilityReview)}
          cancel={() => {
            if (busy.current) return;
            queueReturnFocus(visibilityTrigger(visibilityReview.action));
            setVisibilityReview(undefined);
            setError(undefined);
          }}
        />
      )}
      {draft && (
        <ArtworkDraftReview
          draft={draft}
          slot={slot}
          label={label}
          previewPort={previewPort}
          Preview={Preview}
          previewActions={previewActions}
          mediaContext={mediaContext}
          pending={pending}
          stale={!draftIsCurrent(draft)}
          apply={(framing) => void applyImage(draft, framing)}
          cancel={cancelImageReview}
        />
      )}
      {findOpen && (
        <div hidden={hasReview} inert={hasReview}>
          <SteamGridDbPicker
            key={JSON.stringify([
              cache?.generation,
              port.id,
              port.presentation?.original_game?.id,
              slot,
            ])}
            active={active && !hasReview}
            generation={cache?.generation}
            slot={slot}
            initialTerm={port.name ?? ""}
            disabled={choiceUnavailable}
            selectionPending={pending}
            choose={(gameId, candidate) => void chooseSteamGridDb(gameId, candidate)}
          />
        </div>
      )}
      <ArtworkSlotFeedback
        display={display}
        pending={pending}
        message={message}
        error={error}
        collectionCovers={slot === "cover" ? collectionCovers : undefined}
        hasCollectionImage={collection.some((member) => member.image)}
      />
    </section>
  );
}

function ImageSelectionReview({
  label,
  image,
  sourceLabel,
  focusHeading,
  pending,
  stale,
  previewChanged,
  onApply,
  onCancel,
}: {
  label: string;
  image: string;
  sourceLabel: string;
  focusHeading: boolean;
  pending: boolean;
  stale: boolean;
  previewChanged: boolean;
  onApply: () => void;
  onCancel: () => void;
}) {
  const { t } = useAppTranslation("detail");
  const id = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const apply = useRef<HTMLButtonElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const submitted = useRef(false);
  const [preview, setPreview] = useState<"loading" | "ready" | "failed">("loading");
  const canApply = !pending && !stale && !previewChanged && preview === "ready";
  useLayoutEffect(() => {
    if (focusHeading && !heading.current?.closest("[inert], [hidden]")) heading.current?.focus();
  }, [focusHeading]);
  useLayoutEffect(() => {
    if (pending || !submitted.current) return;
    submitted.current = false;
    const target = (canApply ? apply : cancel).current;
    if (!target?.closest("[inert], [hidden]")) target?.focus();
  }, [pending, canApply]);
  return (
    <form
      aria-labelledby={id}
      className="mt-4 grid gap-3 border-t border-pc-border pt-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (!canApply) return;
        submitted.current = true;
        onApply();
      }}
    >
      <h4 id={id} ref={heading} tabIndex={-1} className="m-0 font-semibold">
        {t("artwork.reviewImage", { role: label })}
      </h4>
      <p className="m-0">{sourceLabel}</p>
      {preview === "failed" ? (
        <p role="alert" className="m-0">
          {t("artwork.previewFailed")}
        </p>
      ) : (
        <img
          src={image}
          alt={label}
          className="bg-pc-subtle h-48 w-full rounded-pc-sm object-contain p-2"
          onLoad={() => setPreview("ready")}
          onError={() => setPreview("failed")}
        />
      )}
      {previewChanged && (
        <p role="alert" className="m-0 text-pc-warning-foreground">
          {t("artwork.reviewPreviewChanged")}
        </p>
      )}
      {!pending && stale && (
        <p role="status" className="m-0 text-pc-warning-foreground">
          {t("artwork.reviewStale")}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <Button ref={apply} type="submit" variant="primary" data-focusable disabled={!canApply}>
          {t("artwork.apply")}
        </Button>
        <Button
          ref={cancel}
          type="button"
          variant="outline"
          data-focusable
          disabled={pending}
          onClick={onCancel}
        >
          {t("artwork.cancel")}
        </Button>
      </div>
    </form>
  );
}

/**
 * Recorded evidence with its dates. `evicted` says whether Portcove removed its
 * copy of the selected image.
 */
export function listingEvidenceText(
  evidence: ArtworkState["provider_listing"][number],
  evicted: boolean,
): string {
  const at = (seconds: number) => new Date(seconds * 1000).toLocaleString();
  const checked = at(evidence.last_checked_at);
  const since = evidence.not_listed_since === null ? undefined : at(evidence.not_listed_since);
  if (evidence.withdrawn_at !== null && evidence.withdrawn_at !== undefined)
    return evicted
      ? `Removed from SteamGridDB (confirmed ${at(evidence.withdrawn_at)}). Portcove removed its copy; the credit is kept.`
      : `Removed from SteamGridDB (confirmed ${at(evidence.withdrawn_at)}). Portcove kept its copy, because you imported this image yourself or another credit still lists it.`;
  if (evidence.last_result.status === "listed")
    return evicted
      ? `Listed again when last checked (${checked}). Choose it again to restore Portcove's copy.`
      : `Listed when last checked (${checked}).`;
  const next =
    "If SteamGridDB's image server reports it gone, or a check at least a day later still finds it missing, Portcove removes its copy unless you imported this image yourself. Your choice and the credit are kept.";
  if (evidence.last_result.status === "not_listed")
    return `Not in SteamGridDB's list when last checked (${checked}). First noticed ${since ?? checked}. ${next}`;
  return since
    ? `Not confirmed when last checked (${checked}). First noticed missing ${since}. ${next}`
    : `Not confirmed when last checked (${checked}).`;
}

export function ArtworkSource({
  state,
  renderedSource,
  collectionCovers,
}: {
  state?: ArtworkState | undefined;
  renderedSource:
    | "local_import"
    | "igdb_cover"
    | "igdb_cover_collection"
    | "catalog_media"
    | "generated_fallback"
    | undefined;
  collectionCovers?: readonly IgdbArtwork[] | undefined;
}) {
  if (state?.choice.suppressed) return <p>Artwork is hidden for this port.</p>;
  if (collectionCovers?.length && usesAutomaticArtwork(state)) {
    return (
      <dl>
        <dt>Source</dt>
        <dd>IGDB covers of games represented by this project.</dd>
        {collectionCovers.map((cover) => (
          <div key={cover.image_sha256}>
            <dt>
              <ExternalLink href={`https://www.igdb.com/games/${cover.game_slug}`}>
                IGDB game {cover.game_id}
              </ExternalLink>
            </dt>
            <dd>
              Cover {cover.cover_id} · image {cover.image_id}
            </dd>
          </div>
        ))}
        {renderedSource === "generated_fallback" && (
          <>
            <dt>Displayed artwork</dt>
            <dd>Fallback artwork while collection images are unavailable.</dd>
          </>
        )}
        <dt>Author and license</dt>
        <dd>See each linked source.</dd>
      </dl>
    );
  }
  if (state?.resolved_source.kind === "catalog_media") {
    const { asset } = state.resolved_source;
    return (
      <dl>
        <dt>Source</dt>
        <dd>
          <ExternalLink href={asset.source_url}>{asset.caption}</ExternalLink>
        </dd>
        <dt>Author and license</dt>
        <dd>
          {asset.attribution} · <ExternalLink href={asset.rights_url}>{asset.license}</ExternalLink>
        </dd>
        {renderedSource === "generated_fallback" && (
          <>
            <dt>Displayed artwork</dt>
            <dd>The catalog image is unavailable.</dd>
          </>
        )}
      </dl>
    );
  }
  if (state?.resolved_source.kind === "igdb_cover") {
    const mapping = state.resolved_source.artwork;
    return (
      <dl>
        <dt>Source</dt>
        <dd>
          <ExternalLink href={`https://www.igdb.com/games/${mapping.game_slug}`}>
            IGDB game and cover
          </ExternalLink>
          {mapping.match_kind === "underlying-game" ? " · underlying game" : " · port"}
        </dd>
        <dt>IGDB IDs</dt>
        <dd>
          Game {mapping.game_id} · cover {mapping.cover_id} · image {mapping.image_id}
        </dd>
        <dt>Author and license</dt>
        <dd>Not provided with this catalog mapping; see the linked source.</dd>
        {renderedSource === "generated_fallback" && (
          <>
            <dt>Displayed artwork</dt>
            <dd>Generated fallback; the IGDB cover is unavailable.</dd>
          </>
        )}
      </dl>
    );
  }
  const asset = state?.selection;
  if (!asset)
    return state ? (
      <FallbackSource state={state} />
    ) : (
      <p>Artwork information is unavailable. Refresh to try again.</p>
    );
  const credits = state.attribution;
  if (credits.length > 0)
    return (
      <dl>
        <dt>Source</dt>
        <dd>
          {credits.map((credit) => (
            <span key={`${credit.provider}:${credit.asset_id}`} className="block">
              <ExternalLink
                href={`https://www.steamgriddb.com/${credit.role === "logo" ? "logo" : credit.role === "hero_banner" ? "hero" : "grid"}/${credit.asset_id}`}
              >
                SteamGridDB image {credit.asset_id}
              </ExternalLink>{" "}
              by {credit.author_name}
            </span>
          ))}
        </dd>
        {state.provider_listing.length > 0 && (
          <>
            <dt>SteamGridDB listing</dt>
            <dd>
              {state.provider_listing.map((evidence) => (
                <span key={`${evidence.provider}:${evidence.asset_id}`} className="block">
                  {listingEvidenceText(evidence, state.evicted_at !== null)}
                </span>
              ))}
            </dd>
          </>
        )}
        <dt>Image</dt>
        <dd>
          {asset.width} × {asset.height} · {asset.format.toUpperCase()} ·{" "}
          {formatBytes(asset.byte_size)} ·{" "}
          {state.evicted_at === null ? "local copy" : "copy removed"}
        </dd>
        <dt>Chosen</dt>
        <dd>{new Date((credits[0]?.fetched_at ?? asset.imported_at) * 1000).toLocaleString()}</dd>
        <dt>Author and license</dt>
        <dd>
          Made by the credited SteamGridDB artist. Use it under SteamGridDB's terms; Portcove does
          not grant permission to share it.
        </dd>
        {renderedSource === "generated_fallback" && (
          <>
            <dt>Displayed artwork</dt>
            <dd>Generated fallback; the chosen image is not currently rendered.</dd>
          </>
        )}
      </dl>
    );
  return (
    <dl>
      <dt>Source</dt>
      <dd>Local import: {asset.original_name}</dd>
      <dt>Image</dt>
      <dd>
        {asset.width} × {asset.height} · {asset.format.toUpperCase()} ·{" "}
        {formatBytes(asset.byte_size)}
      </dd>
      <dt>Imported</dt>
      <dd>{new Date(asset.imported_at * 1000).toLocaleString()}</dd>
      <dt>Author and license</dt>
      <dd>Not provided with this local image.</dd>
      {renderedSource === "generated_fallback" && (
        <>
          <dt>Displayed artwork</dt>
          <dd>Generated fallback; the selected local image is not currently rendered.</dd>
          <dt>Fallback identity</dt>
          <dd>{state.generated_fallback.identity}</dd>
        </>
      )}
    </dl>
  );
}

function FallbackSource({ state }: { state: ArtworkState }) {
  return (
    <dl>
      <dt>Source</dt>
      <dd>Generated by Portcove; no external image asset is used.</dd>
      <dt>Style</dt>
      <dd>Fallback style {state.generated_fallback.style_version}</dd>
      <dt>Identity</dt>
      <dd>{state.generated_fallback.identity}</dd>
    </dl>
  );
}
