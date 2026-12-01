import assert from "node:assert/strict";
import test from "node:test";
import {
  allowDigestRequest,
  digestComment,
  digestCommentLimit,
  digestMarker,
  markedComment,
  receiptUrl,
} from "./maintenance-digest-delivery.mts";

void test("a digest is marked by its exact bytes and found only on a workflow-bot comment", () => {
  const marker = digestMarker('{"entries":[1]}\n');
  assert.match(marker, /^<!-- portcove-maintenance-digest sha256:[0-9a-f]{64} -->$/u);
  assert.notEqual(marker, digestMarker('{"entries":[2]}\n'));
  const url = "https://github.com/o/r/issues/4129#issuecomment-7";
  assert.equal(
    markedComment(
      [
        { user: { login: "someone" }, body: `quoted ${marker}`, html_url: "https://x/1" },
        { user: { login: "github-actions[bot]" }, body: "other digest", html_url: "https://x/2" },
        { user: { login: "github-actions[bot]" }, body: `digest\n${marker}`, html_url: url },
      ],
      marker,
    ),
    url,
  );
  assert.equal(markedComment([null, 4, { body: marker }], marker), null);
});

void test("a long digest is cut at a line and keeps its header and marker", () => {
  const line = "- port:a ok → needs-attention\n";
  const markdown = line.repeat(Math.ceil((digestCommentLimit * 2) / line.length));
  const body = digestComment({ entries: 2, markdown, marker: "<!-- m -->", runUrl: "https://r" });
  assert.ok(body.length < 65_536);
  assert.ok(body.startsWith("### Maintenance changes: 2\n\nScheduled run: https://r\n\n"));
  assert.match(
    body,
    /_Truncated\. The complete digest is in the run's maintenance report artifact\._/u,
  );
  assert.ok(body.trimEnd().endsWith("<!-- m -->"));
  const short = digestComment({ entries: 1, markdown: line, marker: "<!-- m -->", runUrl: "r" });
  assert.doesNotMatch(short, /Truncated/u);
});

void test("only the digest issue's comments are reachable and receipts must name that issue", () => {
  const allow = allowDigestRequest("o/r", 4129);
  const at = (route: string) => new URL(`https://api.github.com${route}`);
  assert.ok(allow("GET", at("/repos/o/r/issues/4129/comments")));
  assert.ok(allow("POST", at("/repos/o/r/issues/4129/comments")));
  assert.ok(allow("GET", at("/repositories/1354613114/issues/4129/comments")));
  assert.ok(!allow("POST", at("/repositories/1354613114/issues/4129/comments")));
  assert.ok(!allow("PATCH", at("/repos/o/r/issues/4129/comments")));
  assert.ok(!allow("POST", at("/repos/o/r/issues/1/comments")));
  assert.ok(!allow("GET", at("/repos/o/other/issues/4129/comments")));
  assert.equal(
    receiptUrl("https://github.com/o/r/issues/4129#issuecomment-12", "o/r", 4129),
    "https://github.com/o/r/issues/4129#issuecomment-12",
  );
  for (const value of [
    undefined,
    "https://github.com/o/r/issues/1#issuecomment-12",
    "https://github.com/o/rx/issues/4129#issuecomment-12",
    "https://github.com/o/r/issues/4129#issuecomment-0",
  ])
    assert.throws(() => receiptUrl(value, "o/r", 4129));
});
