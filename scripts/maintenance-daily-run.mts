/**
 * The daily maintenance operation (#9713). GitHub delivers this repository's
 * schedules hours late or not at all, so `maintenance-inventory-due.yml`
 * dispatches the same operation from green `main` CI as `purpose: daily`. A
 * daily run is the protected `maintenance-inventory.yml` on `main`, started by
 * its schedule or dispatched with exactly that purpose; every producer and
 * consumer that admitted only a schedule event admits both, through these two
 * predicates. The callers keep their own repository, workflow, ref and head
 * checks.
 */

/** The run name `maintenance-inventory.yml` gives a `purpose: daily` dispatch. */
export const dailyMaintenanceTitle = "Maintenance inventory / daily";

/** Inside the running job: the workflow sets `PORTCOVE_MAINTENANCE_DAILY`. */
export function isDailyMaintenanceEvent(environment: NodeJS.ProcessEnv) {
  return (
    environment.GITHUB_EVENT_NAME === "schedule" ||
    (environment.GITHUB_EVENT_NAME === "workflow_dispatch" &&
      environment.PORTCOVE_MAINTENANCE_DAILY === "true")
  );
}

/** A run read back from the Actions API: its event and run name. */
export function isDailyMaintenanceRun(run: { event?: unknown; display_title?: unknown }) {
  return (
    run.event === "schedule" ||
    (run.event === "workflow_dispatch" && run.display_title === dailyMaintenanceTitle)
  );
}
