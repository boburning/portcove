import type { TFunction } from "i18next";
import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { Trans } from "react-i18next";
import { desktopApi } from "../api";
import type { PortIntent, PortIntentMode } from "../types";
import { useAppTranslation } from "../localization";
import { errorText } from "../view-model";
import { Button } from "./ui/button";
import { requestStandingSetup } from "../features/game-file-discovery/use-standing-setup";
import { NextAttemptTime, waitingRetry } from "../features/game-file-discovery/next-attempt";

const choices: readonly PortIntentMode[] = [
  "discover_only",
  "notify",
  "set_up_when_ready",
  "ignored",
];

/** Each choice's label and explanation by static key, so extraction keeps every form. */
function choiceCopy(t: TFunction<"gameFiles">, mode: PortIntentMode) {
  switch (mode) {
    case "discover_only":
      return { label: t("intent.discoverOnly.label"), detail: t("intent.discoverOnly.detail") };
    case "notify":
      return { label: t("intent.notify.label"), detail: t("intent.notify.detail") };
    case "set_up_when_ready":
      return { label: t("intent.setUpWhenReady.label"), detail: t("intent.setUpWhenReady.detail") };
    case "ignored":
      return { label: t("intent.ignored.label"), detail: t("intent.ignored.detail") };
  }
}

type Props = {
  portId: string;
  generation: number;
  installed?: boolean | undefined;
};

/**
 * The player's remembered choice for one game. Core stores it and decides
 * readiness; this control only shows and changes the choice.
 */
export function SetupIntentChoice(props: Props) {
  return (
    <BoundSetupIntentChoice key={JSON.stringify([props.portId, props.generation])} {...props} />
  );
}

function BoundSetupIntentChoice({ portId, generation, installed = false }: Props) {
  const { t } = useAppTranslation("gameFiles");
  const name = useId();
  const [intent, setIntent] = useState<PortIntent>();
  const [loaded, setLoaded] = useState(false);
  const [reading, setReading] = useState(true);
  const [readFailed, setReadFailed] = useState(false);
  const [readRequest, setReadRequest] = useState(0);
  const [saving, setSaving] = useState<PortIntentMode>();
  const [error, setError] = useState<string>();
  // This context owns serialized reads and writes until its bound view unmounts.
  const owner = useRef({ active: true, pending: true });
  useLayoutEffect(() => {
    const current = { active: true, pending: true };
    owner.current = current;
    return () => {
      current.active = false;
    };
  }, []);

  useEffect(() => {
    const scope = owner.current;
    scope.pending = true;
    desktopApi
      .portIntents(generation)
      .then((intents) => {
        if (!scope.active) return;
        setIntent(intents.find((candidate) => candidate.port_id === portId));
        setLoaded(true);
        setReadFailed(false);
      })
      .catch((value: unknown) => {
        if (!scope.active) return;
        setReadFailed(true);
        setError(errorText(value));
      })
      .finally(() => {
        if (!scope.active) return;
        scope.pending = false;
        setReading(false);
      });
  }, [generation, portId, readRequest]);

  const reread = () => {
    const scope = owner.current;
    if (!scope.active || scope.pending) return;
    scope.pending = true;
    setReading(true);
    setError(undefined);
    setReadRequest((request) => request + 1);
  };

  const current: PortIntentMode = intent?.mode ?? "discover_only";
  const busy = saving !== undefined;
  const unavailable = !loaded || reading || readFailed;
  const choose = async (mode: PortIntentMode) => {
    const scope = owner.current;
    if (!scope.active || scope.pending || !loaded || readFailed) return;
    scope.pending = true;
    setSaving(mode);
    setError(undefined);
    try {
      const saved = await desktopApi.setPortIntent(portId, mode, generation);
      if (scope.active) setIntent(saved);
      if (mode === "set_up_when_ready") requestStandingSetup();
    } catch (value) {
      if (scope.active) setError(errorText(value));
    } finally {
      scope.pending = false;
      if (scope.active) setSaving(undefined);
    }
  };

  return (
    <fieldset className="mt-6 grid min-w-0 gap-2 text-sm wrap-anywhere" aria-busy={busy || reading}>
      <legend className="text-base">{t("intent.legend")}</legend>
      <SetupIntentRadios
        t={t}
        name={name}
        confirmed={loaded ? current : undefined}
        unavailable={unavailable}
        saving={saving}
        choose={(mode) => void choose(mode)}
      />
      {!loaded && reading && !readFailed && <p role="status">{t("intent.reading")}</p>}
      <RemovedInstallChoice
        t={t}
        intent={intent}
        installed={installed}
        disabled={unavailable || busy}
        choose={(mode) => void choose(mode)}
      />
      <SetupIntentFailure t={t} intent={intent} />
      {error && <p role="alert">{error}</p>}
      {(readFailed || readRequest > 0) && (
        <Button
          data-focusable
          variant="outline"
          className="justify-self-start"
          disabled={reading || busy}
          focusableWhenDisabled={reading || busy}
          onClick={reread}
        >
          {reading ? t("intent.reading") : t("intent.readAgain")}
        </Button>
      )}
    </fieldset>
  );
}

function RemovedInstallChoice({
  t,
  intent,
  installed,
  disabled,
  choose,
}: {
  t: TFunction<"gameFiles">;
  intent: PortIntent | undefined;
  installed: boolean;
  disabled: boolean;
  choose: (mode: PortIntentMode) => void;
}) {
  if (!intent?.explicitly_uninstalled_at || installed) return null;
  const mode = intent.mode;
  return (
    <div>
      <p>{t("intent.uninstalled")}</p>
      {mode !== "discover_only" && mode !== "ignored" && (
        <Button
          data-focusable
          variant="outline"
          disabled={disabled}
          onClick={({ currentTarget }) => {
            // Reusing the choice may remove this button on successful readback.
            if (document.activeElement === currentTarget) {
              currentTarget
                .closest("fieldset")
                ?.querySelector<HTMLInputElement>('input[type="radio"]:checked')
                ?.focus();
            }
            choose(mode);
          }}
        >
          {t("intent.useAgain", { choice: choiceCopy(t, mode).label })}
        </Button>
      )}
    </div>
  );
}

function SetupIntentRadios({
  t,
  name,
  confirmed,
  unavailable,
  saving,
  choose,
}: {
  t: TFunction<"gameFiles">;
  name: string;
  confirmed: PortIntentMode | undefined;
  unavailable: boolean;
  saving: PortIntentMode | undefined;
  choose: (mode: PortIntentMode) => void;
}) {
  return choices.map((mode) => {
    const { label, detail } = choiceCopy(t, mode);
    const savingThisChoice = saving === mode;
    return (
      <label key={mode} className="flex cursor-pointer items-start gap-3">
        <input
          className="shrink-0"
          aria-label={label}
          aria-describedby={`${name}-${mode}`}
          type="radio"
          name={name}
          value={mode}
          checked={confirmed === mode}
          disabled={unavailable || (saving !== undefined && !savingThisChoice)}
          aria-disabled={savingThisChoice || undefined}
          onClick={(event) => {
            // Native disabling blurs this radio. Keep it focusable and block activation.
            if (savingThisChoice) event.preventDefault();
          }}
          onChange={() => choose(mode)}
        />
        <span>
          <strong>{label}</strong>
          <span id={`${name}-${mode}`} className="block text-pc-muted-foreground">
            {detail}
          </span>
        </span>
      </label>
    );
  });
}

function SetupIntentFailure({
  t,
  intent,
}: {
  t: TFunction<"gameFiles">;
  intent: PortIntent | undefined;
}) {
  if (!intent?.failure) return null;
  // Keep Core's failure text exact. Only a lasting failure waits for an input change.
  const reason = <bdi>{intent.failure}</bdi>;
  const retry = intent.temporary_retry;
  return (
    <p>
      {waitingRetry(retry) ? (
        <Trans
          t={t}
          i18nKey="intent.failedTemporaryNext"
          components={{ reason, time: <NextAttemptTime at={retry.retry_after} /> }}
        />
      ) : retry ? (
        <Trans t={t} i18nKey="intent.failedTemporary" components={{ reason }} />
      ) : (
        <Trans t={t} i18nKey="intent.failed" components={{ reason }} />
      )}
    </p>
  );
}
