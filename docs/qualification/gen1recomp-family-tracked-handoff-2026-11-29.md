# Gen1Recomp family managed route and tracked handoff · November 29, 2026

**Status:** draft source evidence. Native acceptance is pending.

These ten definitions move from non-owning registration to the managed `generated-cache` route that Pokémon Red (`gen1recomp`) uses:

- `pokemon-{blue,yellow,gold,silver,crystal,firered,leafgreen,ruby,sapphire,emerald}-gen1recomp`, issues #2866 to #2875.

The owning decision and reassessment are on #2926. Upstream was read at `bryanthaboi/gen1recomp@53ad85ca5480cb6d52a578e01c24854ae21ae242`. Nothing upstream was executed and no original was used.

## Updater ownership

`POKEPORT_PORTMASTER_MANAGED=1` makes all three update entry points return before touching payloads or the network:

- `src/update/Boot.lua:401`;
- `src/update/Check.lua:264`, `:314` and `:332`;
- `src/core/Prelaunch.lua:23`.

This is the same switch [reviewed for Red](gen1-updater-ownership-2026-10-28.json). Mod updates are outside the rule.

## Process lifetime

On a fused Windows build, `HostShell.restart` (`src/core/HostShell.lua:251-317`) calls `WinApi.spawn` with `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP` on its own executable, then quits. Its ordinary callers are mod Apply & Restart and the GBA return to the launcher.

The spawn does not request `CREATE_BREAKAWAY_FROM_JOB`, so the successor stays in the session job inside the installation. Each definition therefore declares `windows_tracked_handoff`.

On Linux the restart is an in-place `execv`, which keeps the process ID.

## Original identities

Upstream's importer accepts each original by exact SHA-1 from `src/core/GameVersion.lua`. The new identities (`pokemon-blue`, `-yellow`, `-firered`, `-leafgreen`, `-ruby`, `-sapphire`, `-emerald`) carry one variant per accepted revision. Gold, Silver and Crystal reuse their existing identities.

`POKEPORT_IMPORT_ROM` hands the copied original to that importer, and `--game=<id>` selects the game (`main.lua:961-1003`).

## Player data

With `portable.txt`, `SaveData.persistenceFs` (`src/core/SaveData.lua:605-617`) and CacheFs write under the installation root. `persistent_paths` declares every root that holds progress, settings or user content:

- **Settings:** `options.lua` and its `.bak` and `.tmp`; `launcher-window.cfg`.
- **Progress:** `saves/` (slot namespaces and trade/box journals); `box/` (cross-game Pokémon storage); `mod_storage/`; the game's flat legacy `save_<game>.lua` set with `.bak`, `.tmp`, `_trade` and `_xtrade`.
- **Cart saves:** `save_cart_*` files, declared as prefix/suffix patterns.
- **User content:** `mods/`, `mod_compat/`, `mod_cache/`, `asset_packs/`, `roms/` (kept original copy), `skins/`, `shaders/`, `exports/`, `prints/`.
- **Derived cache:** `<game>/`, carried as one unit. `CacheContract` re-checks its marker after an engine update.

Some writers stay in the OS LÖVE profile (`pokemon-love2d`) even in portable mode, and are external and user-owned:

- `carts/` (installed carts) and `profiles/` (exported mod lists);
- `save/mod-derived/`;
- transient handoff and download files.

The disabled updater writes `updates/`.

## Not claimed

- native acceptance, gameplay, or earned-save continuity across restart, update or rollback;
- macOS: existing registrations keep working, but a new macOS route needs its own qualification;
- files from other games that a player imports through the launcher into the same installation;
- the held `persistent_paths` gap in the managed Red definition.

## Acceptance required before merge

Run natively on Windows with legitimately owned originals, for one Game Boy title and one GBA title:

1. fresh install and import;
2. Play;
3. mod Apply & Restart, and GBA return, with the session still tracked;
4. close;
5. update and rollback, with progress preserved;
6. removal.
