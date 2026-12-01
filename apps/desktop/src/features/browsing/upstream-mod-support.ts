import type { PortListing } from "../../types";

export type UpstreamModSupport = NonNullable<PortListing["upstream_mod_support"]>;

/**
 * The listing's upstream mod support statement while it is still fresh. A
 * cached catalog may outlive the statement; from `fresh_until` on, or with an
 * unreadable clock, the detail views treat it as absent.
 */
export function currentUpstreamModSupport(
  listing: Pick<PortListing, "upstream_mod_support"> | null | undefined,
  now: number = Date.now(),
): UpstreamModSupport | undefined {
  const support = listing?.upstream_mod_support;
  if (!support) return undefined;
  const freshUntil = Date.parse(support.fresh_until);
  return Number.isFinite(freshUntil) && now < freshUntil ? support : undefined;
}
