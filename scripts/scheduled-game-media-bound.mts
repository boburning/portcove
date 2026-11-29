/**
 * Due identities in one scheduled game-media pass. The producer selects at most
 * this many and the publisher refuses a receipt that names more. 80 keeps the
 * measured image transfer (about 0.25 MB per identity) inside the pass's 32 MiB
 * allowance and the publisher's 24 MiB media observation budget.
 */
export const scheduledGameMediaDueLimit = 80;
