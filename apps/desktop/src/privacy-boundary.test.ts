import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath, URL } from "node:url";
import { expect, it } from "vite-plus/test";

// See docs/NETWORK-REQUESTS.md. These checks find new paths for review; an empty
// result is not proof that no telemetry exists.
const reportingPackageMarkers = [
  "sentry",
  "opentelemetry",
  "otlp",
  "datadog",
  "newrelic",
  "bugsnag",
  "rollbar",
  "honeybadger",
  "@segment/",
  "segment-analytics",
  "mixpanel",
  "posthog",
  "amplitude",
  "appcenter",
  "applicationinsights",
  "google-analytics",
  "gtag",
  "firebase",
  "logrocket",
  "fullstory",
  "hotjar",
  "plausible",
  "telemetry",
];

const desktop = fileURLToPath(new URL("..", import.meta.url));

function reportingPackage(name: string) {
  const lower = name.toLowerCase();
  return reportingPackageMarkers.find((marker) => lower.includes(marker));
}

it("ships no analytics, telemetry, crash-report or remote-logging package", () => {
  const manifest = JSON.parse(readFileSync(join(desktop, "package.json"), "utf8")) as {
    dependencies?: Record<string, string>;
  };
  const flagged = Object.keys(manifest.dependencies ?? {}).filter(reportingPackage);
  expect(flagged).toEqual([]);
  expect(reportingPackage("@sentry/react")).toBe("sentry");
  expect(reportingPackage("react-i18next")).toBeUndefined();
});

function productionSources(directory: string, found: string[] = []) {
  for (const name of readdirSync(directory)) {
    const path = join(directory, name);
    if (statSync(path).isDirectory()) {
      if (name !== "dev-scenarios" && name !== "test") productionSources(path, found);
    } else if (/\.(ts|tsx)$/.test(name) && !/\.(test|spec)\.(ts|tsx)$|\.d\.ts$/.test(name)) {
      found.push(path);
    }
  }
  return found;
}

it("makes no direct remote request from the webview", () => {
  // Remote images and data come through native commands; the CSP blocks the rest.
  const direct =
    /\bfetch\(\s*["'`]https?:|new\s+(WebSocket|EventSource)\(|sendBeacon\(|XMLHttpRequest|\bsrc=\{?["'`]https?:/;
  const offenders = productionSources(join(desktop, "src")).filter((path) =>
    direct.test(readFileSync(path, "utf8")),
  );
  expect(offenders).toEqual([]);
});
