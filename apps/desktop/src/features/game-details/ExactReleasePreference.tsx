import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
  type Ref,
} from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/ui/button";
import { Input } from "../../components/ui/input";
import { ManagementRow } from "../../components/ui/patterns";
import { ActionReviewFailure } from "../../components/ActionReviewFailure";
import type { ExactReleaseReview, PortStatus } from "../../types";
import { failurePresentation, formatBytes } from "../../view-model";

type Step = "review" | "pin" | "follow";
type ReviewError = { step: Step; cause?: unknown };

/** Core explains exact-release refusals it can name; other failures keep the
 * task's own fallback, with Core's technical details attached either way. */
function coreExplains(error: unknown) {
  return failurePresentation(error)?.presentation_key.startsWith("exact_release_") === true;
}

function handoffSaveFocus(origin: HTMLButtonElement, chooser: HTMLButtonElement | null) {
  if (origin !== document.activeElement) return;
  const target =
    chooser ??
    origin.closest('[role="tabpanel"]')?.querySelector<HTMLElement>("#detail-section-versions");
  target?.focus();
}

export interface ExactReleaseActions {
  available: () => Promise<boolean>;
  review: (version: string) => Promise<ExactReleaseReview>;
  pin: (review: ExactReleaseReview) => Promise<PortStatus | undefined>;
  follow: () => Promise<PortStatus | undefined>;
}

export function ExactReleasePreference({
  status,
  actions,
  busy,
}: {
  status: PortStatus;
  actions: ExactReleaseActions;
  busy: boolean;
}) {
  const { t } = useTranslation("gameUpdates");
  const id = useId();
  const input = useRef<HTMLInputElement>(null);
  const chooser = useRef<HTMLButtonElement>(null);
  const request = useRef(0);
  const [available, setAvailable] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [version, setVersion] = useState("");
  const [review, setReview] = useState<ExactReleaseReview>();
  const [error, setError] = useState<ReviewError>();
  const [pending, setPending] = useState<Step>();
  const pinned = status.exact_release;
  const held = status.exact_release_hold;
  const availability = actions.available;
  const pinIdentity = JSON.stringify(pinned ?? null);
  const [reviewedPinIdentity, setReviewedPinIdentity] = useState(pinIdentity);

  // A different saved pin retires the review while the chooser stays mounted.
  if (reviewedPinIdentity !== pinIdentity) {
    setReviewedPinIdentity(pinIdentity);
    setExpanded(false);
    setVersion("");
    setReview(undefined);
    setError(undefined);
    setPending(undefined);
  }

  useLayoutEffect(() => {
    request.current++;
  }, [pinIdentity]);

  useEffect(() => {
    let current = true;
    void availability().then(
      (allowed) => {
        if (current) setAvailable(allowed === true);
      },
      () => {
        if (current) setAvailable(false);
      },
    );
    return () => {
      current = false;
    };
  }, [availability, pinIdentity]);

  useEffect(
    () => () => {
      request.current++;
    },
    [],
  );

  useEffect(() => {
    if (expanded) input.current?.focus();
  }, [expanded]);

  async function reviewVersion(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!available || pending || busy) return;
    const current = ++request.current;
    setPending("review");
    setReview(undefined);
    setError(undefined);
    try {
      const result = await actions.review(version);
      if (current === request.current) setReview(result);
    } catch (cause) {
      if (current === request.current) setError({ step: "review", cause });
    } finally {
      if (current === request.current) setPending(undefined);
    }
  }

  function cancelReview() {
    request.current++;
    setReview(undefined);
    setError(undefined);
    setPending(undefined);
    setExpanded(false);
    chooser.current?.focus();
  }

  async function savePreference(
    mode: "pin" | "follow",
    apply: () => Promise<PortStatus | undefined>,
    focusOrigin: HTMLButtonElement,
  ) {
    if (pending || busy) return;
    // Both save buttons can disappear when the preference changes.
    handoffSaveFocus(focusOrigin, chooser.current);
    const current = ++request.current;
    setPending(mode);
    setError(undefined);
    setReview(undefined);
    try {
      const result = await apply();
      if (current !== request.current) return;
      if (!result) {
        setError({ step: mode });
        return;
      }
      setExpanded(false);
      setVersion("");
    } catch (cause) {
      if (current === request.current) setError({ step: mode, cause });
    } finally {
      if (current === request.current) setPending(undefined);
    }
  }

  if (!available && !pinned && !held) return null;
  const saving = pending === "pin" || pending === "follow";

  return (
    <ManagementRow
      title={t("releasePreference.title")}
      description={<ExactReleaseStatus status={status} />}
    >
      <div className="grid min-w-0 gap-2">
        <div className="flex flex-wrap justify-end gap-2">
          {available && (
            <Button
              ref={chooser}
              type="button"
              variant="outline"
              disabled={busy || saving}
              focusableWhenDisabled
              aria-expanded={expanded}
              aria-controls={id}
              onClick={() => (expanded ? cancelReview() : setExpanded(true))}
            >
              {t("releasePreference.choose")}
            </Button>
          )}
          {(pinned || held) && (
            <Button
              type="button"
              variant="outline"
              disabled={busy || Boolean(pending)}
              onClick={(event) =>
                void savePreference("follow", actions.follow, event.currentTarget)
              }
            >
              {t("releasePreference.follow")}
            </Button>
          )}
        </div>
        {available && (
          <ExactReleaseReviewForm
            id={id}
            input={input}
            expanded={expanded}
            version={version}
            review={review}
            busy={busy}
            pending={pending}
            saving={saving}
            onVersionChange={(next) => {
              setVersion(next);
              setReview(undefined);
              setError(undefined);
            }}
            onReview={reviewVersion}
            onCancel={cancelReview}
            onPin={(selection, origin) =>
              void savePreference("pin", () => actions.pin(selection), origin)
            }
          />
        )}
        {error !== undefined && <ExactReleaseError error={error} />}
      </div>
    </ManagementRow>
  );
}

function ExactReleaseStatus({ status }: { status: PortStatus }) {
  const { t } = useTranslation("gameUpdates");
  const pinned = status.exact_release;
  const held = status.exact_release_hold;
  const latest = status.last_update_check?.check.channel_latest_version;
  const summary = held
    ? held.reason === "channel-mismatch"
      ? t("releasePreference.heldChannel")
      : t("releasePreference.heldUnreadable")
    : pinned
      ? t("releasePreference.pinned", { version: pinned.version })
      : t("releasePreference.following");
  return (
    <div role="status">
      <p>{summary}</p>
      {pinned && latest && <p>{t("releasePreference.channelCandidate", { version: latest })}</p>}
    </div>
  );
}

function ExactReleaseReviewForm({
  id,
  input,
  expanded,
  version,
  review,
  busy,
  pending,
  saving,
  onVersionChange,
  onReview,
  onCancel,
  onPin,
}: {
  id: string;
  input: Ref<HTMLInputElement>;
  expanded: boolean;
  version: string;
  review: ExactReleaseReview | undefined;
  busy: boolean;
  pending: Step | undefined;
  saving: boolean;
  onVersionChange: (version: string) => void;
  onReview: (event: FormEvent<HTMLFormElement>) => Promise<void>;
  onCancel: () => void;
  onPin: (review: ExactReleaseReview, origin: HTMLButtonElement) => void;
}) {
  const { t } = useTranslation("gameUpdates");
  const reviewing = pending === "review";
  const disabled = busy || Boolean(pending);
  return (
    <div id={id} hidden={!expanded}>
      <form
        aria-labelledby={id + "-label"}
        className="grid min-w-0 gap-2"
        onSubmit={(event) => void onReview(event)}
      >
        <label htmlFor={id + "-tag"} id={id + "-label"}>
          {t("releasePreference.tag")}
        </label>
        <Input
          ref={input}
          id={id + "-tag"}
          name="tag"
          required
          maxLength={255}
          autoCapitalize="none"
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          disabled={busy || saving}
          readOnly={reviewing}
          value={version}
          onChange={(event) => onVersionChange(event.currentTarget.value)}
        />
        <div className="flex flex-wrap justify-end gap-2">
          <Button
            type="submit"
            variant="outline"
            disabled={disabled}
            focusableWhenDisabled={reviewing}
          >
            {reviewing ? t("releasePreference.reviewing") : t("releasePreference.review")}
          </Button>
          <Button type="button" variant="ghost" disabled={saving} onClick={onCancel}>
            {t("releasePreference.cancel")}
          </Button>
        </div>
      </form>
      <div className="mt-3 grid min-w-0 gap-2 text-sm wrap-anywhere">
        <p role="status">
          {review &&
            t("releasePreference.package", {
              version: review.selection.version,
              filename: review.selection.filename,
              size: formatBytes(review.selection.size),
            })}
        </p>
        {review && (
          <>
            <p>{t("releasePreference.pinConsequence")}</p>
            <p>{t("releasePreference.saveCompatibility")}</p>
            <Button
              type="button"
              className="justify-self-end"
              disabled={disabled}
              onClick={(event) => onPin(review, event.currentTarget)}
            >
              {t("releasePreference.pin")}
            </Button>
          </>
        )}
      </div>
    </div>
  );
}

function ExactReleaseError({ error }: { error: ReviewError }) {
  const { t } = useTranslation("gameUpdates");
  const fallback =
    error.step === "review"
      ? t("releasePreference.reviewFailed")
      : error.step === "pin"
        ? t("releasePreference.pinFailed")
        : t("releasePreference.followFailed");
  return (
    <div className="max-w-72 text-sm wrap-anywhere">
      {error.cause === undefined ? (
        <p role="status">{fallback}</p>
      ) : (
        <ActionReviewFailure
          error={error.cause}
          summary={coreExplains(error.cause) ? undefined : fallback}
        />
      )}
    </div>
  );
}
