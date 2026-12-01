import { Fragment, useId, useState, useRef, type ReactNode, type RefObject } from "react";
import { Popover } from "@base-ui/react/popover";
import { Menu } from "@base-ui/react/menu";
import { Heart, EyeOff, Eye, Check, Folder, Plus } from "lucide-react";
import { Trans } from "react-i18next";
import { Button } from "../../components/ui/button";
import { Input } from "../../components/ui/input";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogTitle,
  DialogTrigger,
} from "../../components/ui/dialog";
import { controlFocus } from "../../components/ui/control-style";
import type { CatalogEntry } from "../browsing/catalog-entry";
import { originalGame, gameGroupId } from "../browsing/original-game";
import { useAppTranslation } from "../../localization";
import { gameIdentityLabel, gameTitle } from "../../port-identity";
import type { useFavorites } from "../favorites/use-favorites";
import type { useOrganization } from "./use-organization";

export type Organization = ReturnType<typeof useOrganization>;
export function savedGameId(port: CatalogEntry) {
  const identity = originalGame(port);
  return identity ? `game-${identity.id}` : `port-${port.id}`;
}
export function savedForPort(organization: Organization | undefined, port: CatalogEntry): boolean {
  const ids = organization?.snapshot?.saved_game_ids;
  return Boolean(ids?.includes(savedGameId(port)) || ids?.includes(`port-${port.id}`));
}
/** A game is a favorite when either the port-level or the game-level choice marks it. */
export function favoriteForPort(
  organization: Organization | undefined,
  favoriteIds: ReadonlySet<string> | undefined,
  port: CatalogEntry,
): boolean {
  return Boolean(favoriteIds?.has(port.id) || savedForPort(organization, port));
}
/** Resolve legacy port IDs against the full catalog before applying view filters. */
export function favoriteGroupIds(
  universe: readonly CatalogEntry[],
  organization: Organization | undefined,
  favoriteIds: ReadonlySet<string> | undefined,
) {
  return new Set(
    universe.filter((port) => favoriteForPort(organization, favoriteIds, port)).map(gameGroupId),
  );
}

export function organizedPorts(
  ports: CatalogEntry[],
  organization: Organization | undefined,
  selected: string,
  discover = false,
  universe: readonly CatalogEntry[] = ports,
  favoriteIds?: ReadonlySet<string>,
) {
  const snapshot = organization?.snapshot;
  if (!snapshot) return selected === "all" ? ports : [];
  const savedGroups =
    selected === "saved" ? favoriteGroupIds(universe, organization, favoriteIds) : undefined;
  return ports.filter((port) => {
    const hidden = snapshot.hidden_port_ids.includes(port.id);
    if (selected === "hidden") return hidden;
    if (hidden && !discover) return false;
    if (selected === "saved") return savedGroups?.has(gameGroupId(port)) ?? false;
    if (selected === "followed") return snapshot.followed_port_ids.includes(port.id);
    if (selected.startsWith("collection:"))
      return snapshot.collections[selected.slice(11)]?.port_ids.includes(port.id) ?? false;
    return true;
  });
}

export function OrganizationControls({
  organization,
  selected,
  onSelect,
  discover,
  children,
  trigger,
  triggerLabel,
  triggerClassName,
  afterAll,
  allSelected,
  showFavorites = true,
}: {
  afterAll?: ReactNode;
  allSelected?: boolean;
  showFavorites?: boolean;
  children?: ReactNode;
  trigger?: ReactNode;
  triggerLabel?: string;
  triggerClassName?: string;
  organization: Organization;
  selected: string;
  onSelect: (id: string) => void;
  discover: boolean;
}) {
  const { t } = useAppTranslation("organization");
  const [name, setName] = useState("");
  const [editing, setEditing] = useState(Boolean(triggerLabel));
  const allGames = useRef<HTMLButtonElement>(null);
  const snapshot = organization.snapshot;
  const controls = (
    <div
      className="mb-3 flex basis-full flex-wrap items-center gap-2"
      role="group"
      aria-label={discover ? t("group.discover") : t("group.library")}
      data-organization-controls={discover ? "discover" : "library"}
    >
      {[
        ["all", t("view.all")],
        ...(discover
          ? [
              ...(showFavorites ? [["saved", t("view.saved")]] : []),
              ["followed", t("view.followed")],
            ]
          : [["hidden", t("view.hidden")]]),
      ].map(([id, label]) => (
        <Fragment key={id}>
          <Button
            ref={id === "all" ? allGames : undefined}
            data-focusable
            variant={
              (id === "all" ? (allSelected ?? selected === id) : selected === id)
                ? "selected"
                : "ghost"
            }
            size="sm"
            aria-pressed={id === "all" ? (allSelected ?? selected === id) : selected === id}
            disabled={!snapshot && id !== "all"}
            onClick={() => onSelect(id!)}
          >
            {label}
          </Button>
          {id === "all" && afterAll}
        </Fragment>
      ))}
      {!discover &&
        snapshot &&
        Object.entries(snapshot.collections).map(([id, collection]) => (
          <Button
            key={id}
            size="sm"
            data-focusable
            aria-pressed={selected === `collection:${id}`}
            variant={selected === `collection:${id}` ? "selected" : "ghost"}
            onClick={() => onSelect(`collection:${id}`)}
          >
            <Trans
              t={t}
              i18nKey="collection.withCount"
              values={{ total: collection.port_ids.length }}
              components={{ name: <bdi>{collection.name}</bdi> }}
            />
          </Button>
        ))}
      {!discover && (
        <CollectionEditor
          organization={organization}
          editing={editing}
          setEditing={setEditing}
          name={name}
          setName={setName}
          selected={selected}
          selectAll={() => {
            onSelect("all");
            allGames.current?.focus();
          }}
        />
      )}
      {children}
      {organization.failure && (
        <p role="alert" className="basis-full text-sm text-pc-warning-foreground">
          {organization.failure === "read"
            ? snapshot
              ? t("failure.refresh")
              : t("failure.read")
            : t("failure.write")}
          <Button
            variant="link"
            size="sm"
            onClick={() => void organization.refresh()}
            disabled={organization.busy}
          >
            {t("failure.reload")}
          </Button>
        </p>
      )}
    </div>
  );
  if (discover) return controls;
  const selectedCollection = selected.startsWith("collection:")
    ? snapshot?.collections[selected.slice(11)]
    : undefined;
  // One complete trigger message per selection; a collection name stays exact.
  const selectionLabel =
    selected === "all" ? (
      t("trigger.all")
    ) : selected === "hidden" ? (
      t("trigger.hidden")
    ) : selectedCollection ? (
      <Trans
        t={t}
        i18nKey="trigger.collection"
        components={{ name: <bdi>{selectedCollection.name}</bdi> }}
      />
    ) : selected.startsWith("collection:") ? (
      t("trigger.unavailable")
    ) : (
      t("trigger.allGames")
    );
  return (
    <Popover.Root>
      <Popover.Trigger
        render={
          <Button
            variant={selected === "all" || selected === "" ? "outline" : "selected"}
            size="sm"
            className={triggerClassName}
          />
        }
        aria-label={triggerLabel}
      >
        {trigger ?? selectionLabel}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner sideOffset={8} align="start" className="z-(--layer-floating)">
          <Popover.Popup
            data-portcove-focus-scope
            className="shadow-floating max-h-(--available-height) w-[min(30rem,var(--available-width))] overflow-auto rounded-pc-lg border border-pc-border bg-pc-surface p-4 text-sm text-pc-foreground outline-none"
          >
            <Popover.Title className="mb-3 text-base font-semibold">{t("title")}</Popover.Title>
            {controls}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

function CollectionEditor({
  organization,
  editing,
  setEditing,
  name,
  setName,
  selected,
  selectAll,
}: {
  organization: Organization;
  editing: boolean;
  setEditing: (value: boolean) => void;
  name: string;
  setName: (value: string) => void;
  selected: string;
  selectAll: () => void;
}) {
  const { t } = useAppTranslation("organization");
  const inputId = useId();
  const snapshot = organization.snapshot;
  return (
    <details
      className="text-sm"
      open={editing}
      onToggle={(event) => setEditing(event.currentTarget.open)}
    >
      <summary className="disclosure-pad-2 cursor-pointer pe-2">{t("edit.summary")}</summary>
      <form
        className="mt-2 flex max-w-full flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          const collectionName = name.trim();
          if (!collectionName || organization.busy) return;
          void organization
            .commit({
              kind: "upsert_collection",
              collection_id: crypto.randomUUID(),
              name: collectionName,
            })
            .then((saved) => {
              if (saved) setName("");
            });
        }}
      >
        <label htmlFor={inputId}>
          {t("edit.nameLabel")}
          <Input
            id={inputId}
            value={name}
            maxLength={80}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        <Button
          type="submit"
          disabled={!snapshot || organization.busy || !name.trim()}
          variant="outline"
        >
          {t("edit.create")}
        </Button>
      </form>
      {snapshot &&
        Object.entries(snapshot.collections).map(([id, collection]) => (
          <p key={id} className="flex flex-wrap items-center gap-2">
            <bdi>{collection.name}</bdi>
            <Button
              variant="ghost"
              size="sm"
              disabled={organization.busy}
              onClick={() => {
                void organization
                  .commit({ kind: "remove_collection", collection_id: id })
                  .then((removed) => {
                    if (removed && selected === `collection:${id}`) {
                      selectAll();
                    }
                  });
              }}
            >
              {t("edit.remove")}
            </Button>
          </p>
        ))}
      <p className="text-xs text-pc-muted-foreground">{t("edit.note")}</p>
    </details>
  );
}

export function EditCollectionButton({
  collectionId,
  organization,
  fallbackFocus,
}: {
  collectionId: string;
  organization: Organization;
  fallbackFocus: RefObject<HTMLHeadingElement | null>;
}) {
  const { t } = useAppTranslation("organization");
  const input = useRef<HTMLInputElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const inputId = useId();
  const [draft, setDraft] = useState<{ name: string; revision: number }>();
  const [failed, setFailed] = useState(false);
  const snapshot = organization.snapshot;
  const collection = snapshot?.collections[collectionId];
  const name = draft?.name.trim() ?? "";
  const invalid = new TextEncoder().encode(name).length > 120 || /\p{Cc}/u.test(name);
  const stale = draft !== undefined && draft.revision !== snapshot?.revision;
  const canSave = Boolean(
    collection && name && name !== collection.name && !invalid && !stale && !organization.busy,
  );

  return (
    <Dialog
      open={draft !== undefined}
      onOpenChange={(open) => {
        if (open && collection && snapshot) {
          setFailed(false);
          setDraft({ name: collection.name, revision: snapshot.revision });
        } else if (!open && !organization.busy) {
          setDraft(undefined);
        }
      }}
    >
      {collection && (
        <DialogTrigger
          render={<Button ref={trigger} data-focusable type="button" variant="outline" />}
        >
          {t("edit.collection")}
        </DialogTrigger>
      )}
      <DialogContent
        initialFocus={input}
        finalFocus={() => trigger.current ?? fallbackFocus.current}
        showCloseButton={false}
      >
        <DialogTitle>{t("edit.collection")}</DialogTitle>
        <form
          className="grid gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            if (!canSave) return;
            void organization
              .commit({ kind: "upsert_collection", collection_id: collectionId, name })
              .then((saved) => {
                if (saved) setDraft(undefined);
                else setFailed(true);
              });
          }}
        >
          <label htmlFor={inputId}>{t("edit.nameLabel")}</label>
          <Input
            id={inputId}
            ref={input}
            value={draft?.name ?? ""}
            readOnly={organization.busy}
            aria-invalid={invalid || undefined}
            aria-describedby={invalid ? `${inputId}-invalid` : undefined}
            onChange={(event) => {
              const name = event.target.value;
              setDraft((current) => current && { ...current, name });
            }}
          />
          {invalid && <p id={`${inputId}-invalid`}>{t("edit.nameInvalid")}</p>}
          {!collection ? (
            <p role="status">{t("edit.collectionMissing")}</p>
          ) : stale ? (
            <p role="status">{t("edit.collectionChanged")}</p>
          ) : (
            failed && (
              <div>
                <p role="status">{t("failure.write")}</p>
                <Button
                  variant="link"
                  type="button"
                  disabled={organization.busy}
                  onClick={() => void organization.refresh()}
                >
                  {t("failure.reload")}
                </Button>
              </div>
            )
          )}
          <DialogFooter>
            <DialogClose
              render={<Button variant="outline" type="button" disabled={organization.busy} />}
            >
              {t("edit.cancel")}
            </DialogClose>
            <Button type="submit" variant="primary" disabled={!canSave}>
              {t("edit.saveName")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** Collection navigation shares the existing revision-bound preference owner. */
export function SidebarCollections({
  organization,
  selected,
  onSelect,
  children,
}: {
  organization: Organization;
  children?: ReactNode;
  selected: string;
  onSelect: (id: string) => void;
}) {
  const { t } = useAppTranslation("organization");
  const snapshot = organization.snapshot;
  const collections = Object.entries(snapshot?.collections ?? {});
  const knownEmpty = Boolean(snapshot && collections.length === 0);
  return (
    <section className="sidebar-collections" aria-label={t("title")}>
      <div className="sidebar-collections-heading">
        <span>{t("title")}</span>
        <OrganizationControls
          organization={organization}
          selected={selected}
          onSelect={onSelect}
          discover={false}
          trigger={
            knownEmpty ? (
              <>
                <Plus aria-hidden="true" />
                {t("sidebar.createFirst")}
              </>
            ) : (
              <Plus aria-hidden="true" />
            )
          }
          triggerLabel={knownEmpty ? t("sidebar.createFirst") : t("sidebar.manage")}
          triggerClassName={knownEmpty ? "sidebar-collections-create" : ""}
        >
          {children}
        </OrganizationControls>
      </div>
      {collections.map(([id, collection]) => (
        <Button
          key={id}
          data-focusable
          className="sidebar-collection"
          variant={selected === `collection:${id}` ? "selected" : "ghost"}
          aria-pressed={selected === `collection:${id}`}
          aria-label={t("sidebar.collectionLabel", { name: collection.name })}
          title={collection.name}
          onClick={() => onSelect(`collection:${id}`)}
        >
          <Folder aria-hidden="true" />
          <span>
            <bdi>{collection.name}</bdi>
          </span>
          <small>{collection.port_ids.length}</small>
        </Button>
      ))}
      {!snapshot && <p className="sidebar-collections-empty">{t("sidebar.loading")}</p>}
      {Boolean(snapshot?.hidden_port_ids.length) && (
        <Button
          data-focusable
          className="sidebar-collection"
          variant={selected === "hidden" ? "selected" : "ghost"}
          aria-pressed={selected === "hidden"}
          onClick={() => onSelect("hidden")}
        >
          <EyeOff aria-hidden="true" />
          <span>{t("sidebar.hiddenGames")}</span>
          <small>{snapshot?.hidden_port_ids.length}</small>
        </Button>
      )}
      {organization.failure && (
        <p className="sidebar-collections-empty" role="status">
          {organization.failure === "read" ? t("sidebar.failureRead") : t("sidebar.failureWrite")}
        </p>
      )}
    </section>
  );
}

type Favorites = ReturnType<typeof useFavorites>;
export type FavoriteFocusRestore = (
  button: HTMLElement,
  action: () => Promise<boolean>,
) => Promise<void>;

export function FavoriteGameButton({
  port,
  organization,
  favorites,
  groupPorts = [port],
  card = false,
  restoreAfter,
}: {
  port: CatalogEntry;
  groupPorts?: readonly CatalogEntry[] | undefined;
  card?: boolean;
  organization?: Organization | undefined;
  favorites?: Favorites | undefined;
  restoreAfter?: FavoriteFocusRestore | undefined;
}) {
  const { t } = useAppTranslation("organization");
  if (!organization && !favorites) return null;
  const allPorts = groupPorts.length ? groupPorts : [port];
  const favorite = allPorts.some((entry) => favoriteForPort(organization, favorites?.ids, entry));
  const busy = Boolean(organization?.busy || favorites?.busy);
  const unavailable = (organization && !organization.snapshot) || (favorites && !favorites.ids);
  return (
    <Button
      size={card ? "icon-sm" : "sm"}
      className={card ? "collection-art-action collection-favorite" : undefined}
      data-collection-control="favorite"
      title={favorite ? t("favorite.removeTitle") : t("favorite.title")}
      variant={favorite ? "selected" : "ghost"}
      data-focusable
      aria-pressed={favorite}
      aria-label={t("favorite.label", {
        game: originalGame(port) ? gameTitle(port) : gameIdentityLabel(port),
      })}
      aria-busy={busy}
      disabled={Boolean(unavailable || busy || organization?.failure || favorites?.failure)}
      focusableWhenDisabled={!unavailable}
      onClick={(event) => {
        const action = () => changeFavorite(organization, favorites, port, allPorts, !favorite);
        if (restoreAfter) void restoreAfter(event.currentTarget, action);
        else void action();
      }}
    >
      <Heart aria-hidden="true" fill={favorite ? "currentColor" : "none"} />
      {!card && t("favorite.favorite")}
    </Button>
  );
}

async function changeFavorite(
  organization: Organization | undefined,
  favorites: Favorites | undefined,
  port: CatalogEntry,
  groupPorts: readonly CatalogEntry[],
  favorite: boolean,
) {
  if (!organization) {
    return (
      favorites?.setPorts(
        favorite
          ? [port.id]
          : groupPorts.filter((entry) => favorites.ids?.has(entry.id)).map((entry) => entry.id),
        favorite,
      ) ?? false
    );
  }
  const legacyPortIds = groupPorts.map((entry) => entry.id);
  const commitGame = () =>
    organization.commit({
      kind: "set_saved_group",
      game_id: savedGameId(port),
      legacy_port_ids: legacyPortIds,
      saved: favorite,
    });
  const writeGame = favorite || groupPorts.some((entry) => savedForPort(organization, entry));
  if (!favorites) return writeGame && commitGame();
  const clearPorts = favorite ? [] : legacyPortIds.filter((id) => favorites.ids?.has(id));
  return favorites.setPorts(clearPorts, false, writeGame ? commitGame : undefined);
}

export function FavoritePreferenceFailure({
  favorites,
  organization,
  restoreAfter,
}: {
  favorites?: Favorites | undefined;
  organization?: Organization | undefined;
  restoreAfter?: FavoriteFocusRestore | undefined;
}) {
  const { t } = useAppTranslation("organization");
  if (!favorites?.failure && !organization?.failure) return null;
  return (
    <div role="status" className="basis-full text-sm text-pc-warning-foreground">
      <span>{t("favorite.unconfirmed")}</span>
      <Button
        variant="link"
        size="sm"
        disabled={Boolean(favorites?.busy || organization?.busy)}
        focusableWhenDisabled
        onClick={(event) => {
          const refresh = async () => {
            const reads = await Promise.all([favorites?.refresh(), organization?.refresh()]);
            return reads.every((read) => read !== false);
          };
          if (restoreAfter) void restoreAfter(event.currentTarget, refresh);
          else void refresh();
        }}
      >
        {t("favorite.retry")}
      </Button>
    </div>
  );
}

export function OrganizationMenuItems({
  port,
  organization,
  after,
}: {
  port: CatalogEntry;
  organization: Organization;
  after: (action: () => Promise<boolean>) => void;
}) {
  const { t } = useAppTranslation("organization");
  const snapshot = organization.snapshot;
  const hidden = snapshot?.hidden_port_ids.includes(port.id) ?? false;
  const itemClass = `${controlFocus} flex cursor-default items-center gap-2 rounded-pc-sm px-3 py-2 text-sm data-highlighted:bg-pc-selection [&_svg]:size-4 [&_svg]:shrink-0`;
  return (
    <>
      <Menu.Item
        data-collection-control="visibility"
        className={itemClass}
        disabled={!snapshot || organization.busy}
        onClick={() =>
          after(() =>
            organization.commit({ kind: "set_hidden", port_id: port.id, hidden: !hidden }),
          )
        }
      >
        {hidden ? <Eye aria-hidden="true" /> : <EyeOff aria-hidden="true" />}
        {hidden ? t("menu.show") : t("menu.hide")}
      </Menu.Item>
      {snapshot &&
        Object.entries(snapshot.collections).map(([id, collection]) => {
          const member = collection.port_ids.includes(port.id);
          return (
            <Menu.CheckboxItem
              key={id}
              data-collection-control={`collection:${id}`}
              className={itemClass}
              checked={member}
              disabled={organization.busy}
              onCheckedChange={(included) =>
                after(() =>
                  organization.commit({
                    kind: "set_collection_port",
                    collection_id: id,
                    port_id: port.id,
                    included,
                  }),
                )
              }
            >
              <Menu.CheckboxItemIndicator>
                <Check aria-hidden="true" />
              </Menu.CheckboxItemIndicator>
              <bdi>{collection.name}</bdi>
            </Menu.CheckboxItem>
          );
        })}
    </>
  );
}
