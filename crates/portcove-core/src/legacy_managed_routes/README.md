# Managed routes moved to registration (2026-11-29)

BattleShip, F-Zero X G-Diffuser and Gen2Recomped Gold, Silver and Crystal moved
from managed acquisition to guided download and registration on
[#2926](https://github.com/boburning/portcove/issues/2926): their upstream
players install their own updates with no switch that removes every update path.

`definitions-2026-11-29.json` freezes their managed definitions as published at
main `b61ab6ba6`. It is production compatibility data. `install` reads a verified
managed installation of these ports through it only when the installation's
manifest has no captured installed contract, which is the reading such
installations received from the current catalog before the move. Captured
contracts keep precedence. This reader never creates an install, offers an
update, rewrites a manifest or grants authority to the upstream updater.

Retire only after an explicit supported transition or owner-confirmed retirement
accounts for these installed, backup, export and recovery consumers. Catalog
absence and retirement of new managed acquisition are insufficient.
