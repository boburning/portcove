/**
 * Due identities in one scheduled game-media pass. The producer selects at most
 * this many and the publisher refuses a receipt that names more.
 *
 * Maintenance run 46269542918 (2026-11-29) measured about 0.25 MB of images
 * and 3.8 s per identity, so 80 fits the pass's 32 MiB allowance and the
 * publisher's 24 MiB observation budget. The publisher's 40-60 s observation
 * window was not measured at this size: additions it cannot check in time are
 * deferred to a later publish of the same receipt. Raise this only together
 * with the publisher budgets, after observed time and bytes show headroom.
 */
export const scheduledGameMediaDueLimit = 80;
