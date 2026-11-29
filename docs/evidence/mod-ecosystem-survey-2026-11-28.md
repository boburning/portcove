# Mod ecosystem survey, 2026-11-28

Records where catalog ports get their mods, as the basis for the
[shared mod ecosystem](../CATALOG.md#shared-mod-ecosystems) declarations. The
machine-readable findings are in
[mod-ecosystem-survey-2026-11-28.json](mod-ecosystem-survey-2026-11-28.json).

## Method

1. The README of every GitHub-project listing was read on 2026-11-28: 2,740 of
   2,766. The 26 that were unreadable are not assessed.
2. Research scouts classified the mod-related excerpts of the 1,295 READMEs that
   mention mods, texture packs, add-ons, custom levels or a workshop.
3. Each finding was then verified deterministically:
   - a source URL must appear verbatim in the README
   - a "supports mods" claim needs a cited README line that exists and mentions mods
4. 7 findings naming no listed port were dropped, and 5 unsupported claims were
   downgraded.
5. A 20-finding sample had 19 genuine port mod systems.

The scan does not establish absence for the READMEs that never mention mods, or
for anything beyond the README.

## Findings

| Measure                                              | Count |
| ---------------------------------------------------- | ----- |
| Listings whose README states the port loads mods     | 737   |
| Of those, naming a mod source verified in the README | 133   |
| Unclear                                              | 183   |

Mod support falls into five patterns. Each is keyed above the individual port:

| Pattern                                         | Ports (approximate)                   | Key                                                             |
| ----------------------------------------------- | ------------------------------------- | --------------------------------------------------------------- |
| Recompiler toolchain mod loaders                | 300 mod-capable                       | The toolchain's own mod format and folder                       |
| Emulator-format compatibility                   | 180 (77 naming the format explicitly) | The declared format together with the original game             |
| Engine-lineage native catalogs                  | 50 with evidence                      | The engine family (this change)                                 |
| Reimplementations loading original PC game mods | 20                                    | The original game's community                                   |
| Port-specific communities                       | 80                                    | README, GameBanana port section and Quiver lanes (already live) |

## Engine families declared by this change

47 listings declare a family with commit-pinned README or source evidence:

- **idgames:** 35 classic Doom-engine source ports
- **quaddicted:** 5 single-player Quake 1 engines. Ironwail and vkQuake already
  offer Quaddicted through their typed definition source.
- **bananas:** 3 OpenTTD listings
- **contentdb:** Luanti
- **vcmi-repository:** VCMI
- **openra-resource-center:** OpenRA
- **openrct2-plugins:** OpenRCT2

Held for lack of evidence: doom-ascii, Luminoveau Doom, NakedLinuxDoom, Eternity
and MiniQuake have no membership line; DoomXS and FPCDoom show membership but no
PWAD or DeHackEd loading. VCMI and Luanti cite the pinned setting that names
their catalog, because their READMEs do not.

Warzone 2100's addons site now redirects to an archived repository, so it is not
declared. Doomworld refuses unattended page loads (HTTP 403), but its public
`/idgames` JSON API answered.

## Original-game communities added by the follow-up change

17 reimplementations whose README states they load mods made for the original
PC game declare that game's community. Each declaration has commit-pinned README
evidence, and each link's instructions carry the port's own stated limits.

| Family                                       | Listings                        | Stated limit                          |
| -------------------------------------------- | ------------------------------- | ------------------------------------- |
| morrowind (Nexus Mods, Modding OpenMW)       | OpenMW                          | Pre-existing mods can be hit-and-miss |
| fallout-2 (Nexus Mods)                       | Fallout 2 CE                    | Total conversions partially supported |
| fallout-new-vegas (Nexus Mods)               | nv-rs, NVForever                |                                       |
| gta-iii, gta-vice-city (Nexus Mods)          | re3, reVC                       | Asset mods work; code mods do not     |
| jedi-outcast (Mod DB)                        | JK2MV, OpenJK                   |                                       |
| quake-iii-arena (Mod DB, LvL)                | Quake3e, ioquake3 (Q3 and TA)   |                                       |
| cnc-generals (Mod DB)                        | GeneralsX, GZH-Neo              |                                       |
| elite-force (Mod DB)                         | Lilium Voyager                  |                                       |
| serious-sam-first-/second-encounter (Mod DB) | Serious Sam Classic TFE and TSE |                                       |
| kenshi (Nexus Mods)                          | MeitouClient                    | Forgotten Construction Set mods       |

Held as unclear in the scan: OpenJK Jedi Academy, FnQuake3 and the Elite Force
ports without a finding. Nexus Mods refuses unattended page loads, so its game
domains were confirmed from its public games list (for example 16,598 Morrowind
and 42,545 New Vegas mods on 2026-11-28).
