import { join } from "@tauri-apps/api/path";
import {
  createContext,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { desktopApi } from "../api";
import { pickInstallFolder } from "../file-picker";
import { withoutVerbatimPrefix } from "../path-presentation";
import { countMessage } from "../localization";
import { reloadWorkspace } from "../reload-workspace";
import type {
  LibraryRecoveryBundle,
  LibraryRecoveryBundlePlan,
  LibraryRecoveryRestorePlan,
  OperationEvent,
} from "../types";
import { failurePresentation, formatBytes } from "../view-model";
import { ActionReviewFailure } from "./ActionReviewFailure";
import { useRecoveryTransfer } from "./recovery-transfer";
import { NavigationHints } from "./ui";
import { Button } from "./ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from "./ui/dialog";
import { Field } from "./ui/field";
import { Input } from "./ui/input";

type Operation = "create" | "inspect" | "resumeCreation" | "resumeRestore";
type RecoveryFailureAction = "operation" | "verify" | "planCreate" | "planRestore";
type RecoveryFailure = { error: unknown; action: RecoveryFailureAction };

type RecoveryStep = {
  operation: "resumeCreation" | "resumeRestore";
  path: string;
  transferId?: string;
};

type CreationReadback = Pick<
  LibraryRecoveryBundlePlan,
  "destination_root" | "source_library_id" | "plan_sha256"
> & { bundle_id?: string };

type RestoreReadback = Pick<LibraryRecoveryRestorePlan, "destination_root" | "plan_sha256"> & {
  transfer_id?: string;
};

const titles = {
  create: "Create recovery bundle",
  inspect: "Inspect or restore a bundle",
  resumeCreation: "Resume bundle creation",
  resumeRestore: "Resume bundle restore",
} satisfies Record<Operation, string>;

const descriptions = {
  create:
    "Choose where to save a verified copy. Your current library stays selected after creation.",
  inspect: "Verify a saved bundle before choosing a separate library to restore.",
  resumeCreation: "Choose the staging folder Portcove recorded when the copy stopped.",
  resumeRestore: "Choose the destination folder from the interrupted restore.",
} satisfies Record<Operation, string>;

const pathLabels = {
  inspect: "Recovery bundle folder",
  resumeCreation: "Staging folder",
  resumeRestore: "Restore destination",
} satisfies Record<Exclude<Operation, "create">, string>;

const resumeNextSteps = {
  resumeCreation: `Files copied so far stay in the staging folder. If the drive is full, free up space first. Then choose ${titles.resumeCreation}.`,
  resumeRestore: `Files copied so far stay in the restore destination. If the drive is full, free up space first. Then choose ${titles.resumeRestore}.`,
} satisfies Record<RecoveryStep["operation"], string>;

const bundleAuthority =
  "Keep the original computer and its secure credential store available. Verification and restore both require them.";

const coverageNames = {
  application_versions: "Installed game versions",
  user_data: "Library saves and settings",
  source_inbox: "Imported game files",
  backups: "Game-save backups",
  toolchains: "Preparation tools",
  local_artwork: "Local artwork",
} satisfies Record<LibraryRecoveryBundle["coverage"][number]["kind"], string>;

const exclusionNames = {
  external_installations: "External installations",
  external_originals_and_bios: "Original game files and BIOS outside the library",
  external_saves: "Saves outside the library",
  unknown_save_locations: "Unknown save locations",
  host_credentials: "Sign-in credentials",
} satisfies Record<LibraryRecoveryBundle["exclusions"][number], string>;

type BundleScope = { generation: number; libraryRoot: string };
type BundleOpening = BundleScope & { operation: Operation };
type BundleOwner = {
  hidden: boolean;
  start: (opening: BundleOpening) => void;
  reveal: () => void;
};
const BundleContext = createContext<BundleOwner | null>(null);

export function LibraryRecoveryBundleProvider({ children }: { children: ReactNode }) {
  const [opening, setOpening] = useState<BundleOpening>();
  const [visible, setVisible] = useState(true);
  return (
    <BundleContext.Provider
      value={{
        hidden: opening !== undefined && !visible,
        start: (next) => setOpening((current) => current ?? next),
        reveal: () => setVisible(true),
      }}
    >
      {children}
      {opening && (
        <RecoveryBundleDialog
          {...opening}
          visible={visible}
          hide={() => setVisible(false)}
          close={() => {
            setVisible(true);
            setOpening(undefined);
          }}
        />
      )}
    </BundleContext.Provider>
  );
}

export function LibraryRecoveryBundleContinuation() {
  const owner = useContext(BundleContext);
  const button = useRef<HTMLButtonElement>(null);
  const hidden = owner?.hidden ?? false;
  useEffect(() => {
    if (hidden) button.current?.focus();
  }, [hidden]);
  if (!owner?.hidden) return null;
  return (
    <Button ref={button} data-focusable variant="outline" size="sm" onClick={owner.reveal}>
      View recovery bundle operation
    </Button>
  );
}

type BundleControlsProps = BundleScope & { disabled: boolean };

export function LibraryRecoveryBundleControls(props: BundleControlsProps) {
  const owner = useContext(BundleContext);
  if (owner) return <BundleControls {...props} owner={owner} />;
  return (
    <LibraryRecoveryBundleProvider>
      <LibraryRecoveryBundleControls {...props} />
      <LibraryRecoveryBundleContinuation />
    </LibraryRecoveryBundleProvider>
  );
}

function BundleControls({
  generation,
  libraryRoot,
  disabled,
  owner,
}: BundleControlsProps & { owner: BundleOwner }) {
  const open = (operation: Operation) => owner.start({ operation, generation, libraryRoot });
  return (
    <section className="mt-6 grid gap-3">
      <h3>Verified recovery bundles</h3>
      <p>Keep managed game files, saves, settings and backups together in a checked copy.</p>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="primary"
          size="sm"
          disabled={disabled || owner.hidden}
          onClick={() => open("create")}
        >
          {titles.create}
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={disabled || owner.hidden}
          onClick={() => open("inspect")}
        >
          {titles.inspect}
        </Button>
      </div>
      <details>
        <summary className="disclosure-pad-2 cursor-pointer text-sm">
          Resume an interrupted bundle operation
        </summary>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="outline"
            size="sm"
            disabled={disabled || owner.hidden}
            onClick={() => open("resumeCreation")}
          >
            {titles.resumeCreation}
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={disabled || owner.hidden}
            onClick={() => open("resumeRestore")}
          >
            {titles.resumeRestore}
          </Button>
        </div>
      </details>
    </section>
  );
}

function RecoveryBundleDialog({
  operation,
  generation,
  libraryRoot,
  visible,
  hide,
  close,
}: BundleOpening & {
  visible: boolean;
  hide: () => void;
  close: () => void;
}) {
  const descriptionId = useId();
  const destinationErrorId = useId();
  const firstField = useRef<HTMLInputElement>(null);
  const restoreDestinationField = useRef<HTMLInputElement>(null);
  const reviewAction = useRef<HTMLButtonElement>(null);
  const reviewHeading = useRef<HTMLHeadingElement>(null);
  const inFlight = useRef(false);
  const copy = useRecoveryTransfer({ generation, libraryRoot });
  const [destination, setDestination] = useState("");
  const [path, setPath] = useState("");
  const [creation, setCreation] = useState<LibraryRecoveryBundlePlan>();
  const [createReceipt, setCreateReceipt] = useState<CreationReadback>();
  const [verified, setVerified] = useState<LibraryRecoveryBundle>();
  const [restore, setRestore] = useState<LibraryRecoveryRestorePlan>();
  const [restoreReceipt, setRestoreReceipt] = useState<RestoreReadback>();
  const [restored, setRestored] = useState<string>();
  const [transferred, setTransferred] = useState(false);
  const [pending, setPending] = useState("");
  const [failure, setFailure] = useState<RecoveryFailure>();
  const [recovery, setRecovery] = useState<RecoveryStep>();
  const error = failure?.error;
  const destinationOccupied =
    failure?.action === "planRestore" &&
    errorDetail(error, "import_destination_state") === "occupied";
  useEffect(() => {
    const field = restoreDestinationField.current;
    if (!visible || !destinationOccupied || pending || !field) return;
    const { activeElement, body } = field.ownerDocument;
    if (activeElement === reviewAction.current || activeElement === body) field.focus();
  }, [destinationOccupied, pending, visible]);
  const reviewedPlan = creation ?? restore;
  useEffect(() => {
    const heading = reviewHeading.current;
    if (!visible || !reviewedPlan || !heading) return;
    const { activeElement, body } = heading.ownerDocument;
    // The pending button can lose focus when disabled. Respect another control
    // the player chose while the review was loading.
    if (activeElement !== reviewAction.current && activeElement !== body) return;
    heading.focus({ preventScroll: true });
    heading.scrollIntoView({ block: "start", inline: "nearest" });
  }, [reviewedPlan, visible]);
  const run = async (
    status: string,
    work: () => Promise<void>,
    action: RecoveryFailureAction = "operation",
  ) => {
    if (inFlight.current) return;
    inFlight.current = true;
    copy.resetProgress();
    setPending(status);
    setFailure(undefined);
    try {
      await work();
    } catch (failure) {
      setFailure({ error: failure, action });
    } finally {
      inFlight.current = false;
      setPending("");
    }
  };

  const chooseFolder = (edit: (value: string) => void, suggestion?: string) => {
    void run("Choosing a folder…", async () => {
      const choice = await pickInstallFolder("");
      if (choice) edit(suggestion ? await join(choice, suggestion) : choice);
    });
  };

  const editPath = (value: string) => {
    setPath(value);
    setRestoreReceipt(undefined);
    setRecovery(undefined);
    setVerified(undefined);
    setRestore(undefined);
    setFailure(undefined);
  };
  const editDestination = (value: string) => {
    setDestination(value);
    setCreation(undefined);
    setCreateReceipt(undefined);
    setRestoreReceipt(undefined);
    setRecovery(undefined);
    setRestore(undefined);
    setFailure(undefined);
  };

  function transfer<T>(
    action: (currentGeneration: number, onProgress: (event: OperationEvent) => void) => Promise<T>,
    kind: RecoveryStep["operation"],
  ): Promise<T> {
    return copy.transfer(action, {
      onStart: () => {
        setTransferred(true);
        setCreation(undefined);
        setRestore(undefined);
      },
      onComplete: () => setRecovery(undefined),
      onInterrupted: (failure) => {
        const target = recoveryStep(failure, kind);
        if (target) setRecovery(target);
      },
    });
  }

  function acceptRestoredDestination(
    result: { completed: boolean; destination_root: string },
    expected: string,
  ) {
    if (!result.completed || result.destination_root !== expected) {
      throw new Error("Portcove could not verify the reviewed restore destination.");
    }
    setRestored(result.destination_root);
  }

  function resume(target: RecoveryStep) {
    if (inFlight.current) return;
    setRecovery(target);
    void run("Resuming the reviewed operation…", async () => {
      if (target.operation === "resumeCreation") {
        setVerified(
          await transfer(
            (current, observe) =>
              desktopApi.resumeLibraryRecoveryBundle(target.path, current, observe),
            target.operation,
          ),
        );
      } else {
        const result = await transfer(
          (current, observe) =>
            desktopApi.resumeLibraryRecoveryRestore(
              target.path,
              current,
              observe,
              target.transferId,
            ),
          target.operation,
        );
        if (
          !result.completed ||
          (target.transferId &&
            (result.transfer_id !== target.transferId || result.destination_root !== target.path))
        )
          throw new Error("Portcove could not verify the restored library.");
        setRestored(result.destination_root);
      }
    });
  }

  function reviewOrCopyBundle() {
    if (creation) {
      setCreateReceipt(creation);
      void run("Copying and verifying your library…", async () => {
        const bundle = await transfer(
          (current, observe) =>
            desktopApi.createLibraryRecoveryBundle(
              creation.destination_root,
              creation.plan_sha256,
              current,
              observe,
            ),
          "resumeCreation",
        );
        if (
          bundle.path !== creation.destination_root ||
          bundle.source_library_id !== creation.source_library_id
        ) {
          throw new Error("Portcove could not confirm the reviewed bundle.");
        }
        setVerified(bundle);
      });
    } else {
      void run(
        "Checking library coverage…",
        async () => {
          try {
            setCreation(await desktopApi.planLibraryRecoveryBundle(destination, generation));
          } catch (failure) {
            setRecovery(recoveryStep(failure, "resumeCreation"));
            setCreateReceipt(publishedCreationReadback(failure));
            throw failure;
          }
        },
        "planCreate",
      );
    }
  }

  function verifyBundle() {
    void run(
      "Verifying the bundle…",
      async () => setVerified(await desktopApi.inspectLibraryRecoveryBundle(path)),
      "verify",
    );
  }

  function reviewOrRestoreBundle(bundle: LibraryRecoveryBundle) {
    if (restore) {
      setRestoreReceipt(restore);
      void run("Restoring and verifying the new library…", async () => {
        const result = await transfer(
          (current, observe) =>
            desktopApi.restoreLibraryRecoveryBundle(
              restore.bundle.path,
              restore.destination_root,
              restore.plan_sha256,
              current,
              observe,
            ),
          "resumeRestore",
        );
        acceptRestoredDestination(result, restore.destination_root);
      });
    } else {
      void run(
        "Checking the restore destination…",
        async () => {
          try {
            const review = await desktopApi.planLibraryRecoveryRestore(
              bundle.path,
              destination,
              generation,
            );
            if (review.bundle.receipt_sha256 !== bundle.receipt_sha256) {
              setVerified(undefined);
              throw new Error("The bundle changed. Verify it again before restoring.");
            }
            setRestore(review);
          } catch (failure) {
            const step = recoveryStep(failure, "resumeRestore");
            const readback = publishedRestoreReadback(failure);
            if (
              (step || readback) &&
              (errorDetail(failure, "recovery_bundle_id") !== bundle.bundle_id ||
                errorDetail(failure, "recovery_bundle_path") !== bundle.path ||
                errorDetail(failure, "recovery_bundle_receipt_sha256") !== bundle.receipt_sha256)
            ) {
              setVerified(undefined);
              throw new Error("The bundle changed. Verify it again before restoring.");
            }
            setRecovery(step);
            setRestoreReceipt(readback);
            throw failure;
          }
        },
        "planRestore",
      );
    }
  }

  function checkCreatedBundle(receipt: CreationReadback) {
    void run("Checking the reviewed bundle folder…", async () => {
      const bundle = await inspectReviewedBundle(receipt);
      setTransferred(true);
      setVerified(bundle);
    });
  }

  function checkRestoredLibrary(receipt: RestoreReadback) {
    void run("Checking the reviewed restore destination…", async () => {
      const expected = receipt.destination_root;
      try {
        const result = await readReviewedRestore(receipt);
        acceptRestoredDestination(result, expected);
        setTransferred(true);
        setRecovery(undefined);
      } catch (failure) {
        const step = recoveryStep(failure, "resumeRestore");
        if (!receipt.transfer_id && step?.path === expected) setRecovery(step);
        throw failure;
      }
    });
  }

  function dismiss() {
    if (inFlight.current) {
      if (copy.event) hide();
      return;
    }
    if (copy.attempted.current) reloadWorkspace();
    else close();
  }

  const disabled = Boolean(pending) || transferred;

  return (
    <Dialog
      open={visible}
      onOpenChange={(open) => {
        if (!open) dismiss();
      }}
    >
      <DialogContent
        initialFocus={firstField}
        reviewSize="wide"
        showCloseButton={false}
        aria-describedby={descriptionId}
        className="[@media(height>24rem)]:grid-rows-[auto_minmax(0,1fr)_auto] [@media(height>24rem)]:overflow-hidden"
      >
        <DialogTitle className="[@media(height>24rem)]:border-b [@media(height>24rem)]:border-pc-border [@media(height>24rem)]:pb-3">
          {titles[operation]}
        </DialogTitle>
        <div
          role="region"
          aria-label="Recovery details"
          // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- Keyboard input scrolls this named review pane.
          tabIndex={0}
          className="focus-visible:outline-3 focus-visible:-outline-offset-3 focus-visible:outline-pc-ring focus-visible:outline-solid forced-colors:focus-visible:outline-[Highlight] [@media(height>24rem)]:-mx-2 [@media(height>24rem)]:min-h-0 [@media(height>24rem)]:scroll-py-2 [@media(height>24rem)]:overflow-y-auto [@media(height>24rem)]:overscroll-contain [@media(height>24rem)]:p-2"
        >
          <DialogDescription id={descriptionId}>
            {descriptions[operation]} {!verified && bundleAuthority}
          </DialogDescription>
          <NavigationHints />
          <RecoveryFolderFields
            operation={operation}
            transferred={transferred}
            disabled={disabled}
            hasVerifiedBundle={Boolean(verified)}
            path={path}
            destination={destination}
            firstField={firstField}
            restoreDestinationField={restoreDestinationField}
            invalidDescriptionId={destinationOccupied ? destinationErrorId : undefined}
            editPath={editPath}
            editDestination={editDestination}
            chooseFolder={chooseFolder}
          />
          {destinationOccupied && (
            <ActionReviewFailure
              error={error}
              summary="This folder already contains other files, so Portcove didn’t change anything. Choose a new or empty folder to restore the library."
              summaryId={destinationErrorId}
              showMutationSummary={false}
            />
          )}
          <RecoveryReviewSections
            creation={creation}
            verified={verified}
            restore={restore}
            restored={restored}
            reviewHeading={reviewHeading}
          />
          {pending && <RecoveryCopyProgress pending={pending} copy={copy} />}
          {!destinationOccupied && (
            <ActionReviewFailure
              error={error}
              summary={recoveryFailureSummary(failure, recovery, createReceipt, restoreReceipt)}
              showMutationSummary={failure?.action === "operation"}
            />
          )}
          <RecoveryReadbackActions
            pending={Boolean(pending)}
            hasFailure={error !== undefined}
            recovery={recovery}
            creation={createReceipt}
            restore={restoreReceipt}
            verified={verified}
            restored={restored}
            checkCreated={checkCreatedBundle}
            checkRestored={checkRestoredLibrary}
          />
          <RecoveryCorrectionDetails
            error={error}
            recovery={recovery}
            restoreReceipt={restoreReceipt}
            restored={restored}
          />
        </div>
        <RecoveryDialogFooter
          operation={operation}
          path={path}
          transferred={transferred}
          disabled={disabled}
          pending={Boolean(pending)}
          copy={copy}
          recovery={recovery}
          dismiss={dismiss}
          resume={resume}
        >
          <RecoveryReviewActions
            operation={operation}
            transferred={transferred}
            disabled={disabled}
            path={path}
            destination={destination}
            reviewAction={reviewAction}
            recovery={recovery}
            creationReviewed={Boolean(creation)}
            creationPublished={Boolean(createReceipt?.bundle_id)}
            verified={verified}
            restoreReviewed={Boolean(restore)}
            restorePublished={Boolean(restoreReceipt?.transfer_id)}
            reviewOrCopy={reviewOrCopyBundle}
            verify={verifyBundle}
            reviewOrRestore={reviewOrRestoreBundle}
          />
        </RecoveryDialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function RecoveryFolderFields({
  operation,
  transferred,
  disabled,
  hasVerifiedBundle,
  path,
  destination,
  firstField,
  restoreDestinationField,
  invalidDescriptionId,
  editPath,
  editDestination,
  chooseFolder,
}: {
  operation: Operation;
  transferred: boolean;
  disabled: boolean;
  hasVerifiedBundle: boolean;
  path: string;
  destination: string;
  firstField: RefObject<HTMLInputElement | null>;
  restoreDestinationField: RefObject<HTMLInputElement | null>;
  invalidDescriptionId: string | undefined;
  editPath: (value: string) => void;
  editDestination: (value: string) => void;
  chooseFolder: (edit: (value: string) => void, suggestion?: string) => void;
}) {
  if (transferred) return null;
  const creating = operation === "create";
  return (
    <>
      {!creating && (
        <FolderField
          label={pathLabels[operation]}
          value={path}
          disabled={disabled}
          fieldRef={firstField}
          change={editPath}
          browse={() => chooseFolder(editPath)}
        />
      )}
      {(creating || (operation === "inspect" && hasVerifiedBundle)) && (
        <FolderField
          label={creating ? "New bundle folder" : "Restore destination"}
          value={destination}
          disabled={disabled}
          fieldRef={creating ? firstField : restoreDestinationField}
          invalidDescriptionId={invalidDescriptionId}
          change={editDestination}
          browse={() =>
            chooseFolder(
              editDestination,
              creating ? "Portcove Recovery Bundle" : "Portcove Recovered Library",
            )
          }
          chooseParent
        />
      )}
    </>
  );
}

function RecoveryDialogFooter({
  operation,
  path,
  transferred,
  disabled,
  pending,
  copy,
  recovery,
  dismiss,
  resume,
  children,
}: {
  operation: Operation;
  path: string;
  transferred: boolean;
  disabled: boolean;
  pending: boolean;
  copy: ReturnType<typeof useRecoveryTransfer>;
  recovery: RecoveryStep | undefined;
  dismiss: () => void;
  resume: (target: RecoveryStep) => void;
  children: ReactNode;
}) {
  const resumeOperation = operation === "resumeCreation" || operation === "resumeRestore";
  return (
    <DialogFooter className="[@media(height>24rem)]:mt-2 [@media(height>24rem)]:pt-4">
      <Button data-focusable variant="outline" disabled={pending && !copy.event} onClick={dismiss}>
        {pending && copy.event ? "Hide details" : "Close"}
      </Button>
      {pending && copy.copying && (
        <Button
          data-focusable
          variant="outline"
          disabled={copy.cancelRequested}
          onClick={() => void copy.cancelCopy()}
        >
          Cancel copy
        </Button>
      )}
      {recovery && (
        <Button
          data-focusable
          variant="primary"
          disabled={pending}
          onClick={() => resume(recovery)}
        >
          {titles[recovery.operation]}
        </Button>
      )}
      {children}
      {!transferred && resumeOperation && (
        <Button
          data-focusable
          variant="primary"
          disabled={disabled || !path.trim()}
          onClick={() => resume({ operation, path })}
        >
          {titles[operation]}
        </Button>
      )}
    </DialogFooter>
  );
}

function RecoveryReviewActions({
  operation,
  transferred,
  disabled,
  path,
  destination,
  reviewAction,
  recovery,
  creationReviewed,
  creationPublished,
  verified,
  restoreReviewed,
  restorePublished,
  reviewOrCopy,
  verify,
  reviewOrRestore,
}: {
  operation: Operation;
  transferred: boolean;
  disabled: boolean;
  path: string;
  destination: string;
  reviewAction: RefObject<HTMLButtonElement | null>;
  recovery: RecoveryStep | undefined;
  creationReviewed: boolean;
  creationPublished: boolean;
  verified: LibraryRecoveryBundle | undefined;
  restoreReviewed: boolean;
  restorePublished: boolean;
  reviewOrCopy: () => void;
  verify: () => void;
  reviewOrRestore: (bundle: LibraryRecoveryBundle) => void;
}) {
  if (transferred) return null;
  return (
    <>
      {operation === "create" && !recovery && !creationPublished && (
        <Button
          ref={reviewAction}
          data-focusable
          variant="primary"
          disabled={disabled || !destination.trim()}
          onClick={reviewOrCopy}
        >
          {creationReviewed ? "Copy and verify" : "Review bundle creation"}
        </Button>
      )}
      {operation === "inspect" && !verified && (
        <Button
          data-focusable
          variant="primary"
          disabled={disabled || !path.trim()}
          onClick={verify}
        >
          Verify bundle
        </Button>
      )}
      {operation === "inspect" && verified && !recovery && !restorePublished && (
        <Button
          ref={reviewAction}
          data-focusable
          variant="primary"
          disabled={disabled || !destination.trim()}
          onClick={() => reviewOrRestore(verified)}
        >
          {restoreReviewed ? "Restore library" : "Review restore"}
        </Button>
      )}
    </>
  );
}

function RecoveryReadbackActions({
  pending,
  hasFailure,
  recovery,
  creation,
  restore,
  verified,
  restored,
  checkCreated,
  checkRestored,
}: {
  pending: boolean;
  hasFailure: boolean;
  recovery: RecoveryStep | undefined;
  creation: CreationReadback | undefined;
  restore: RestoreReadback | undefined;
  verified: LibraryRecoveryBundle | undefined;
  restored: string | undefined;
  checkCreated: (receipt: CreationReadback) => void;
  checkRestored: (receipt: RestoreReadback) => void;
}) {
  return (
    <>
      {creation && (creation.bundle_id || hasFailure) && !recovery && !verified && (
        <Button
          data-focusable
          variant="outline"
          className="justify-self-start"
          aria-disabled={pending}
          onClick={() => checkCreated(creation)}
        >
          {creation.bundle_id ? "Verify published bundle" : "Check reviewed bundle again"}
        </Button>
      )}
      {restore && (restore.transfer_id || hasFailure) && !restored && (
        <Button
          data-focusable
          variant="outline"
          className="justify-self-start"
          aria-disabled={pending}
          onClick={() => checkRestored(restore)}
        >
          {restore.transfer_id ? "Check restored library" : "Check reviewed restore again"}
        </Button>
      )}
    </>
  );
}

function RecoveryReviewSections({
  creation,
  verified,
  restore,
  restored,
  reviewHeading,
}: {
  creation: LibraryRecoveryBundlePlan | undefined;
  verified: LibraryRecoveryBundle | undefined;
  restore: LibraryRecoveryRestorePlan | undefined;
  restored: string | undefined;
  reviewHeading: RefObject<HTMLHeadingElement | null>;
}) {
  return (
    <>
      {creation && (
        <section aria-label="Creation review" className="grid gap-2">
          <h3 ref={reviewHeading} tabIndex={-1} className="text-sm font-semibold">
            Review what Portcove will copy
          </h3>
          <PathValue label="Source library" value={creation.source_root} />
          <PathValue label="Bundle destination" value={creation.destination_root} />
          <p>Required space {formatBytes(creation.required_bytes)}</p>
          <p>Use a destination that supports folders private to your account.</p>
          <BundleCoverage coverage={creation.coverage} exclusions={creation.exclusions} />
        </section>
      )}
      {verified && (
        <section aria-label="Verified recovery bundle" className="grid gap-2">
          <h3 className="text-sm font-semibold" role="status">
            Bundle verified
          </h3>
          <PathValue label="Bundle folder" value={verified.path} />
          <p>{bundleAuthority}</p>
          <BundleCoverage coverage={verified.coverage} exclusions={verified.exclusions} />
          <details>
            <summary data-focusable>Verification details</summary>
            <PathValue label="Bundle ID" value={verified.bundle_id} />
            <PathValue label="Receipt SHA-256" value={verified.receipt_sha256} />
          </details>
        </section>
      )}
      {restore && (
        <section aria-label="Restore review" className="grid gap-2">
          <h3 ref={reviewHeading} tabIndex={-1} className="text-sm font-semibold">
            Review the restore destination
          </h3>
          <PathValue label="Restore destination" value={restore.destination_root} />
          <p>
            Required space {formatBytes(restore.required_bytes)}. Your current library stays
            selected.
          </p>
        </section>
      )}
      {restored && (
        <section className="grid gap-2">
          <h3 role="status" className="text-sm font-semibold">
            Library restored
          </h3>
          <PathValue label="Restored library" value={restored} />
          <p>
            To use it, close this review and choose the restored folder under Library and storage.
          </p>
        </section>
      )}
    </>
  );
}

async function inspectReviewedBundle(receipt: CreationReadback) {
  const bundle = await desktopApi.inspectLibraryRecoveryBundle(
    receipt.destination_root,
    receipt.plan_sha256,
  );
  if (
    bundle.path !== receipt.destination_root ||
    bundle.source_library_id !== receipt.source_library_id ||
    (receipt.bundle_id && bundle.bundle_id !== receipt.bundle_id)
  ) {
    throw new Error("The verified bundle does not match the reviewed copy.");
  }
  return bundle;
}

async function readReviewedRestore(receipt: RestoreReadback) {
  const result = await desktopApi.readLibraryRecoveryRestore(
    receipt.destination_root,
    receipt.plan_sha256,
  );
  if (receipt.transfer_id && result.transfer_id !== receipt.transfer_id) {
    throw new Error("The restored library does not match the reviewed transfer.");
  }
  return result;
}

function recoveryFailureSummary(
  failure: RecoveryFailure | undefined,
  recovery: RecoveryStep | undefined,
  creation: CreationReadback | undefined,
  restore: RestoreReadback | undefined,
) {
  switch (failure?.action) {
    case "verify": {
      const feedback = failurePresentation(failure.error);
      if (!feedback || feedback.presentation_key === "verification_failed")
        return "Portcove couldn’t verify this bundle. Check the folder and verify again, or choose another bundle.";
      break;
    }
    case "planCreate":
      if (creation?.bundle_id)
        return "A previous copy was published to this folder. Check the bundle to verify its contents.";
      if (recovery?.operation === "resumeCreation")
        return "An interrupted copy is waiting for this bundle folder.";
      break;
    case "planRestore":
      if (restore?.transfer_id)
        return "This bundle was restored to this folder. Check the recorded restore result.";
      if (recovery?.operation === "resumeRestore")
        return "An interrupted restore is waiting in this folder.";
      break;
  }
  return undefined;
}

function RecoveryCorrectionDetails({
  error,
  recovery,
  restoreReceipt,
  restored,
}: {
  error: unknown;
  recovery: RecoveryStep | undefined;
  restoreReceipt: RestoreReadback | undefined;
  restored: string | undefined;
}) {
  const action = errorDetail(error, "recovery_action");
  const recordedBundleFolder = errorDetail(error, "recovery_destination");
  return (
    <>
      {action === "discard_game_update_acquisition" && (
        <section className="grid gap-2" aria-label="Retained update download">
          <p>
            Open Versions for the game below. If a download is still running, let it finish or
            cancel it. If Versions offers preparation, you can review that step. You can also review
            deleting the retained download. Then review bundle creation again.
          </p>
          <PathValue label="Port" value={errorDetail(error, "port_id") ?? ""} />
          <PathValue
            label="Update download ID"
            value={errorDetail(error, "acquisition_id") ?? ""}
          />
        </section>
      )}
      {action === "review_managed_installation_location" && (
        <section className="grid gap-2" aria-label="Managed installation outside the library">
          <p>
            This installation blocks the bundle. Open Manage for the game below, choose Review
            library default, then choose Review moving existing versions. After the versions move to
            the library default, review bundle creation again.
          </p>
          <PathValue label="Port" value={errorDetail(error, "port_id") ?? ""} />
          <PathValue label="Installation ID" value={errorDetail(error, "install_id") ?? ""} />
        </section>
      )}
      {recordedBundleFolder && (
        <PathValue label="Recorded bundle folder" value={recordedBundleFolder} />
      )}
      {restoreReceipt?.transfer_id && !restored && (
        <PathValue label="Recorded restore destination" value={restoreReceipt.destination_root} />
      )}
      {recovery && (
        <>
          <p>{resumeNextSteps[recovery.operation]}</p>
          <PathValue
            label={
              recovery.operation === "resumeCreation" ? "Staging folder" : "Restore destination"
            }
            value={recovery.path}
          />
        </>
      )}
    </>
  );
}

function RecoveryCopyProgress({
  pending,
  copy: { cancelRequested, copying, verifying, cancelFailure },
}: {
  pending: string;
  copy: Pick<
    ReturnType<typeof useRecoveryTransfer>,
    "cancelRequested" | "copying" | "verifying" | "cancelFailure"
  >;
}) {
  const status = cancelRequested
    ? "Stopping the copy… Files copied so far stay in place so you can resume later."
    : copying
      ? "Copying recovery data…"
      : verifying
        ? "Verifying recovery data. Keep Portcove open until verification finishes."
        : pending;
  return (
    <div className="grid gap-2">
      <p role="status">{status}</p>
      {copying && copying.total && copying.total > 0 ? (
        <div className="grid gap-1">
          <progress
            aria-label="Recovery data copied"
            className="w-full"
            value={copying.completed}
            max={copying.total}
          />
          <span>
            {formatBytes(copying.completed)} of {formatBytes(copying.total)}
          </span>
        </div>
      ) : null}
      <ActionReviewFailure error={cancelFailure} />
    </div>
  );
}

function FolderField({
  label,
  value,
  disabled,
  fieldRef,
  invalidDescriptionId,
  change,
  browse,
  chooseParent,
}: {
  label: string;
  value: string;
  disabled: boolean;
  fieldRef?: RefObject<HTMLInputElement | null> | undefined;
  invalidDescriptionId?: string | undefined;
  change: (value: string) => void;
  browse: () => void;
  chooseParent?: boolean;
}) {
  return (
    <Field label={label}>
      <div className="grid min-w-0 gap-2 min-[48rem]:grid-cols-[minmax(0,1fr)_auto]">
        <Input
          ref={fieldRef}
          data-focusable
          disabled={disabled}
          aria-invalid={invalidDescriptionId ? true : undefined}
          aria-describedby={invalidDescriptionId}
          value={value}
          onChange={(event) => change(event.target.value)}
        />
        <Button data-focusable variant="outline" disabled={disabled} onClick={browse}>
          {chooseParent ? "Choose parent folder" : "Choose folder"}
        </Button>
      </div>
    </Field>
  );
}

/** Shows a Core value as the player knows it; callers keep the raw value for identity. */
function PathValue({ label, value }: { label: string; value: string }) {
  return (
    <p className="m-0 grid gap-1 text-sm">
      <span className="font-medium">{label}</span>
      <code dir="ltr" className="wrap-anywhere [unicode-bidi:isolate]">
        {withoutVerbatimPrefix(value)}
      </code>
    </p>
  );
}

function BundleCoverage({
  coverage,
  exclusions,
}: Pick<LibraryRecoveryBundle, "coverage" | "exclusions">) {
  return (
    <div className="grid gap-2">
      <dl className="m-0 grid gap-1 text-sm">
        {coverage.map((entry) => (
          <div key={entry.kind} className="flex flex-wrap justify-between gap-x-4">
            <dt>{coverageNames[entry.kind]}</dt>
            <dd className="m-0 tabular-nums">
              {countMessage(entry.files, "retainedFiles")} · {formatBytes(entry.bytes)}
            </dd>
          </div>
        ))}
      </dl>
      <h4 className="text-sm font-semibold">Excluded from this bundle</h4>
      <ul className="m-0 list-disc ps-5 text-sm">
        {exclusions.map((entry) => (
          <li key={entry}>{exclusionNames[entry]}</li>
        ))}
      </ul>
    </div>
  );
}

function publishedCreationReadback(error: unknown): CreationReadback | undefined {
  if (errorDetail(error, "recovery_action") !== "read_published_recovery_bundle") return;
  const destination = errorDetail(error, "recovery_destination");
  const source = errorDetail(error, "recovery_source_library_id");
  const digest = errorDetail(error, "recovery_plan_sha256");
  const bundleId = errorDetail(error, "recovery_bundle_id");
  if (destination && source && digest && bundleId)
    return {
      destination_root: destination,
      source_library_id: source,
      plan_sha256: digest,
      bundle_id: bundleId,
    };
}

function publishedRestoreReadback(error: unknown): RestoreReadback | undefined {
  if (errorDetail(error, "recovery_action") !== "read_published_recovery_restore") return;
  const destination = errorDetail(error, "import_destination");
  const digest = errorDetail(error, "recovery_restore_plan_sha256");
  const transferId = errorDetail(error, "transfer_id");
  if (destination && digest && transferId)
    return { destination_root: destination, plan_sha256: digest, transfer_id: transferId };
}

function recoveryStep(
  error: unknown,
  operation: RecoveryStep["operation"],
): RecoveryStep | undefined {
  if (operation === "resumeCreation") {
    const path = errorDetail(error, "recovery_staging");
    return path ? { operation, path } : undefined;
  }
  if (errorDetail(error, "recovery_action") !== "resume_library_recovery_restore") return;
  const path = errorDetail(error, "import_destination");
  const transferId = errorDetail(error, "transfer_id");
  return path && transferId ? { operation, path, transferId } : undefined;
}

function errorDetail(error: unknown, key: string): string | undefined {
  if (!error || typeof error !== "object" || !("details" in error)) return;
  const details = error.details;
  if (!details || typeof details !== "object") return;
  if (!(key in details)) return;
  const value = (details as Record<string, unknown>)[key];
  return typeof value === "string" && value.length ? value : undefined;
}
