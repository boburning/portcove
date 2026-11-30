import { enrollmentTableName } from "./catalog-generated-registration.mts";

/**
 * Every committed file `generate-catalog.mts` writes, relative to the
 * repository root. None is an authoring source. The generator writes exactly
 * these paths, and the staged check regenerates them all to resolve a
 * conflict, so the two cannot drift apart.
 */
export const generatedCatalogOutputs = {
  catalog: "crates/portcove-core/catalog/catalog.json",
  listings: "crates/portcove-core/catalog/listings.json",
  routeEnrollment: "crates/portcove-core/catalog/route-enrollment.generated.json",
  generatedRegistration: `crates/portcove-core/catalog/${enrollmentTableName}`,
  managedSetupReview: "apps/desktop/src/managed-setup-review.generated.json",
  acceptedRouteExpectations:
    "crates/portcove-core/src/testdata/accepted-route-expectations.generated.json",
  managedRouteTests: "crates/portcove-core/src/testdata/managed-route-tests.generated.rs",
  preparedRouteTests: "crates/portcove-core/src/testdata/prepared-route-tests.generated.rs",
  retainedPreparedTests: "crates/portcove-core/src/testdata/retained-prepared-tests.generated.rs",
} as const;
