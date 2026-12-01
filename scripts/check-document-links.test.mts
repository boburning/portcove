import test from "node:test";
import assert from "node:assert/strict";
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  writeFileSync,
  symlinkSync,
  mkdirSync,
  rmSync,
} from "node:fs";
import path from "node:path";
import os from "node:os";
import { checkDocumentLinks } from "./check-document-links.mts";
void test("new informational pages check local targets and anchors", () => {
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-links-"));
  try {
    writeFileSync(path.join(root, "target.md"), "# Working target\n");
    writeFileSync(path.join(root, "new.md"), "[valid](target.md#working-target)\n");
    checkDocumentLinks(root, ["new.md"]);
    for (const target of ["missing.md", "target.md#missing", "../outside.md"]) {
      writeFileSync(path.join(root, "new.md"), `[link](${target})\n`);
      assert.throws(() => checkDocumentLinks(root, ["new.md"]));
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

void test("checks real source lines and allocated GitHub heading IDs", () => {
  const root = mkdtempSync(path.join(os.tmpdir(), "portcove-anchors-"));
  try {
    writeFileSync(
      path.join(root, "guide.md"),
      "# Intro\n## Intro\n## Intro-1\n```sh\n# Example\n```\n<span id='legacy'></span>\n## _Managed_ modes and `route_id`\n",
    );
    writeFileSync(path.join(root, "code.ts"), "one\ntwo\n");
    for (const ref of [
      "guide.md#intro-1",
      "guide.md#intro-1-1",
      "guide.md#legacy",
      "guide.md#L2",
      "guide.md#managed-modes-and-route_id",
      "guide.md?plain=1#L2-L3",
      "code.ts#L1-L2",
    ]) {
      writeFileSync(path.join(root, "new.md"), `[link](${ref})\n`);
      checkDocumentLinks(root, ["new.md"]);
    }
    for (const ref of [
      "guide.md#intro-9",
      "guide.md#example",
      "guide.md#L9",
      "code.ts#L0",
      "code.ts#L3",
      "code.ts#L2-L1",
    ]) {
      writeFileSync(path.join(root, "new.md"), `[link](${ref})\n`);
      assert.throws(() => checkDocumentLinks(root, ["new.md"]));
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

void test("line references only read regular files inside the repository", () => {
  const base = mkdtempSync(path.join(os.tmpdir(), "portcove-line-files-"));
  try {
    const root = path.join(base, "repo");
    mkdirSync(root);
    mkdirSync(path.join(base, "outside"));
    writeFileSync(path.join(base, "outside", "notes.txt"), "one\n");
    symlinkSync(path.join(base, "outside"), path.join(root, "linked"), "junction");
    for (const ref of ["linked/notes.txt#L1", ".#L1"]) {
      writeFileSync(path.join(root, "new.md"), `[lines](${ref})\n`);
      assert.throws(() => checkDocumentLinks(root, ["new.md"]), /regular repository file/u);
    }
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

// The restriction register cites limits by file and name, so a renamed or removed
// limit fails here instead of leaving a stale row. Every production bound constant
// must be named in the register or in the reviewed exclusions below: a new or
// removed bound constant needs a register edit in the same change.
const registerExclusions: Record<string, string> = {
  // Reviewed: names that match the bound pattern but bound nothing.
  "crates/portcove-core/src/signed_catalog.rs MAX_CATALOG_LIMIT_MESSAGE":
    "the refusal message for MAX_CATALOG_BYTES (CD-03), not a bound",
};

const boundSegments = new Set([
  "MAX",
  "MAXIMUM",
  "LIMIT",
  "LIMITS",
  "BOUND",
  "BOUNDS",
  "CAP",
  "BUDGET",
]);
const rustBound = /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const|static)\s+([A-Z][A-Z0-9_]*)\b/u;
const scriptBound = /^(?:export\s+)?const\s+([A-Za-z_$][\w$]*)\s*(?::[^=]+)?=/u;
const camelBound =
  /^(?:max|maximum)[A-Z0-9]|(?:Max|Maximum|Limit|Limits|Bound|Bounds|Budget|Cap|Ceiling)$/u;
const nonProduction =
  /(?:^|\/)tests?\/|(?:^|\/)fixtures?\/|_tests?\.rs$|\.(?:test|spec)\.|test_support|test_http|\.d\.ts$|\.generated\./u;

function* registerSources(root: string, relative: string): Generator<string> {
  for (const entry of readdirSync(path.join(root, relative), { withFileTypes: true })) {
    const child = path.posix.join(relative, entry.name);
    if (entry.isDirectory()) {
      if (entry.name !== "node_modules" && entry.name !== "generated")
        yield* registerSources(root, child);
    } else if (/\.(?:rs|ts|tsx|mts)$/u.test(entry.name) && !nonProduction.test(child)) yield child;
  }
}

const isBoundName = (name: string) =>
  /^[A-Z][A-Z0-9_]*$/u.test(name)
    ? name.split("_").some((segment) => boundSegments.has(segment))
    : camelBound.test(name);

const blankRustText = (text: string) =>
  text.replace(/[^\r\n]+/gu, (line) => " ".repeat(line.length));

function maskRustLiteralsAndComments(source: string) {
  const tokens =
    /\/\/[^\r\n]*|\/\*|\b(?:b|c)?r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\(?:u\{[\da-fA-F_]+\}|x[\da-fA-F]{2}|[^\r\n])|[^'\\\r\n])'/gu;
  const commentDelimiters = /\/\*|\*\//gu;
  let masked = "";
  let end = 0;
  for (let token; (token = tokens.exec(source));) {
    masked += source.slice(end, token.index);
    end = tokens.lastIndex;
    if (token[0] === "/*") {
      commentDelimiters.lastIndex = end;
      let depth = 1;
      for (let delimiter; depth > 0 && (delimiter = commentDelimiters.exec(source));) {
        depth += delimiter[0] === "/*" ? 1 : -1;
      }
      end = depth === 0 ? commentDelimiters.lastIndex : source.length;
      tokens.lastIndex = end;
    }
    masked += blankRustText(source.slice(token.index, end));
  }
  return masked + source.slice(end);
}

function productionRustSource(source: string) {
  const code = maskRustLiteralsAndComments(source);
  const testAttributes = /^[\t ]*#\[\s*cfg\s*\(\s*test\s*\)\s*\]/gmu;
  const delimiters = /[[\]{}();]/gu;
  let production = "";
  let end = 0;
  for (let attribute; (attribute = testAttributes.exec(code));) {
    production += code.slice(end, attribute.index);
    end = testAttributes.lastIndex;
    // Skip the remaining outer attributes, including multiline ones.
    while (/^\s*#\[/u.test(code.slice(end))) {
      delimiters.lastIndex = end;
      let depth = 0;
      for (let delimiter; (delimiter = delimiters.exec(code));) {
        if (delimiter[0] === "[") depth++;
        if (delimiter[0] === "]") {
          depth--;
          if (depth === 0) break;
        }
      }
      end = delimiters.lastIndex;
    }
    const requiresSemicolon =
      /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+\w+\s*:|(?:static|use|type|let)\b)/u.test(
        code.slice(end),
      );
    delimiters.lastIndex = end;
    let depth = 0;
    for (let delimiter; (delimiter = delimiters.exec(code));) {
      const symbol = delimiter[0];
      if (symbol === "[" || symbol === "(" || symbol === "{") depth++;
      if (symbol === "]" || symbol === ")" || symbol === "}") depth--;
      if (depth < 0) {
        end = delimiter.index;
        break;
      }
      // An out-of-line module ends at ';'. An inline module ends at its
      // own matching '}', after which the file can still contain production code.
      if (depth === 0 && (symbol === ";" || (symbol === "}" && !requiresSemicolon))) {
        end = delimiters.lastIndex;
        break;
      }
      end = code.length;
    }
    production += blankRustText(code.slice(attribute.index, end));
    testAttributes.lastIndex = end;
  }
  return production + code.slice(end);
}

// Production bound constants: Rust constants and statics with a MAX, MAXIMUM, LIMIT,
// BOUND, CAP or BUDGET name segment, and top-level TypeScript constants named like a
// bound (`MAX_ITEMS`, `maxItems`, `maximumBytes`, `requestLimit`, `pageBound`).
function productionBoundConstants(root: string) {
  const roots = readdirSync(path.join(root, "crates"))
    .map((crate) => `crates/${crate}/src`)
    .concat(["apps/desktop/src-tauri/src", "apps/desktop/src", "scripts"]);
  const found = new Set<string>();
  for (const file of roots
    .filter((directory) => existsSync(path.join(root, directory)))
    .flatMap((directory) => [...registerSources(root, directory)])) {
    const rust = file.endsWith(".rs");
    const source = readFileSync(path.join(root, file), "utf8");
    for (const line of (rust ? productionRustSource(source) : source).split(/\r?\n/u)) {
      const name = (rust ? rustBound : scriptBound).exec(line)?.[1];
      if (name && isBoundName(name)) found.add(`${file} ${name}`);
    }
  }
  return [...found];
}

// A cited name must occur as a whole word: `MAX_ITEMS` does not match `MAX_ITEMS_2`.
function occurs(source: string, name: string) {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/gu, "\\$&");
  const before = /^[\w$]/u.test(name) ? "(?<![\\w$])" : "";
  const after = /[\w$]$/u.test(name) ? "(?![\\w$])" : "";
  return new RegExp(before + escaped + after, "u").test(source);
}

function registerCitations(register: string) {
  const cited = new Set<string>();
  const problems: string[] = [];
  const cite = (file: string, names: string[]) => {
    // Workflow files hold workflow-level bounds such as a due period (#9713).
    if (!/^(?:crates|apps|scripts|\.github\/workflows)\/[\w./-]+$/u.test(file))
      problems.push(`not a path: ${file}`);
    for (const name of names) cited.add(`${file} ${name}`);
  };
  let section = "";
  for (const line of register.split(/\r?\n/u)) {
    section = /^## ([A-Z])\. /u.exec(line)?.[1] ?? (line.startsWith("## ") ? "" : section);
    const cells = line.split(/(?<!\\)\|/u).map((cell) => cell.trim());
    // Section B rows: | Id | `path` `name`, `name`; `path` `name` | ...
    if (section === "B" && /^[A-Z]{2}-\d{2}$/u.test(cells[1] ?? ""))
      for (const segment of (cells[2] ?? "").split(";")) {
        const [file, ...names] = [...segment.matchAll(/`([^`]+)`/gu)].map((match) => match[1]!);
        if (file) cite(file, names);
        else problems.push(`row ${cells[1]} has no cited file`);
      }
    // Appendix F rows: | `NAME` | `path` | ...
    if (section === "F" && /^`[A-Za-z_$]/u.test(cells[1] ?? "")) {
      const file = /^`([^`]+)`$/u.exec(cells[2] ?? "")?.[1];
      if (file)
        cite(
          file,
          [...cells[1]!.matchAll(/`([^`]+)`/gu)].map((match) => match[1]!),
        );
      else problems.push(`named bound ${cells[1]} has no single cited file`);
    }
  }
  return { cited, problems };
}

void test("restriction register citations resolve and name every production bound constant", () => {
  const root = path.resolve(import.meta.dirname, "..");
  const register = readFileSync(path.join(root, "docs/RESTRICTION-REGISTER.md"), "utf8");
  const { cited, problems } = registerCitations(register);
  assert.ok(cited.size > 200, "the register cites its limits");
  const sources = new Map<string, string | undefined>();
  for (const citation of cited) {
    const [file, name] = citation.split(/ (.*)/su) as [string, string];
    if (!sources.has(file)) {
      const absolute = path.join(root, file);
      sources.set(file, existsSync(absolute) ? readFileSync(absolute, "utf8") : undefined);
    }
    const source = sources.get(file);
    if (source === undefined) problems.push(`missing file: ${file}`);
    else if (!occurs(source, name)) problems.push(`${file} no longer contains \`${name}\``);
  }
  for (const constant of productionBoundConstants(root))
    if (!cited.has(constant) && !(constant in registerExclusions))
      problems.push(`unregistered bound (add a register row or appendix F entry): ${constant}`);
  for (const excluded of Object.keys(registerExclusions))
    if (cited.has(excluded)) problems.push(`excluded bound is also registered: ${excluded}`);
  assert.deepEqual([...new Set(problems)], []);
});

void test("the restriction register summary states appendix F's actual row and class counts", () => {
  const root = path.resolve(import.meta.dirname, "..");
  const register = readFileSync(path.join(root, "docs/RESTRICTION-REGISTER.md"), "utf8");
  const start = register.indexOf("\n## F. Other named bounds");
  assert.ok(start >= 0, "appendix F exists");
  const next = register.indexOf("\n## ", start + 1);
  const appendix = register.slice(start, next < 0 ? undefined : next);
  const classes = new Map<string, number>();
  let rows = 0;
  for (const line of appendix.split("\n")) {
    if (!line.startsWith("| `")) continue;
    rows++;
    const value = line.split("|")[4]!.trim();
    classes.set(value, (classes.get(value) ?? 0) + 1);
  }
  assert.match(register, new RegExp(`Appendix F has ${rows} rows of further named bounds\\.`, "u"));
  const order = [...classes.keys()].sort((left, right) =>
    left === "UNKNOWN" ? 1 : right === "UNKNOWN" ? -1 : Number(left) - Number(right),
  );
  const stated = order.map((value) => `class ${value} ${classes.get(value)}`).join(", ");
  assert.ok(
    register.includes(`Appendix F by class: ${stated}.`),
    `expected "Appendix F by class: ${stated}."`,
  );
});

void test("restriction register matching uses whole words and bound-shaped names", () => {
  assert.ok(occurs("const MAX_ITEMS: usize = 1;", "MAX_ITEMS"));
  assert.ok(!occurs("const MAX_ITEMS_2: usize = 1;", "MAX_ITEMS"));
  assert.ok(!occurs("const maxItemsTotal = 1;", "maxItems"));
  assert.ok(occurs('hints: ["dhewm3-1."]', '"dhewm3-1."'));
  assert.ok(occurs("backups.slice(0, 3)", "backups.slice(0, 3)"));
  for (const name of [
    "MAX_ITEMS",
    "PAGE_LIMIT",
    "maxItems",
    "maximumBytes",
    "requestLimit",
    "pageBound",
    "readCeiling",
  ])
    assert.ok(isBoundName(name), name);
  for (const name of ["CAPABILITY_V2", "MAXIMIZE", "maxim", "limitedMode", "boundary", "capture"])
    assert.ok(!isBoundName(name), name);
});

void test("Rust bound scanning resumes after each test-only item", () => {
  const source = [
    "const MAX_BEFORE: usize = 1;",
    "#[cfg(test)]",
    '#[path = "tests.rs"]',
    "mod tests;",
    "const MAX_AFTER_DECLARATION: usize = 2;",
    "#[cfg(test)]",
    "mod inline_tests {",
    '    const CLOSE: &str = "}";',
    "    /* } /* nested comment */",
    "    const MAX_COMMENT: usize = 3;",
    "    */",
    '    const OPEN: &str = r##"{ "#',
    "    const MAX_RAW_STRING: usize = 4;",
    '    "##;',
    "    const CLOSE_CHARACTER: char = '}';",
    "    mod nested {",
    "        const MAX_NESTED: usize = 5; // }",
    "    }",
    "    const MAX_INLINE: usize = 6;",
    "}",
    "const MAX_AFTER_INLINE: usize = 7;",
    "#[cfg(test)]",
    "const MAX_TEST_ONLY: usize = {",
    "    const MAX_TEST_INITIALIZER: usize = 8;",
    "    MAX_TEST_INITIALIZER",
    "};",
    'const COOKED: &str = "',
    "#[cfg(test)]",
    "const MAX_IN_STRING: usize = 9;",
    '";',
    "// #[cfg(test)]",
    "const MAX_AFTER_COMMENT: usize = 10;",
  ].join("\n");
  const names = productionRustSource(source)
    .split("\n")
    .map((line) => rustBound.exec(line)?.[1])
    .filter((name): name is string => name !== undefined && isBoundName(name));
  assert.deepEqual(names, [
    "MAX_BEFORE",
    "MAX_AFTER_DECLARATION",
    "MAX_AFTER_INLINE",
    "MAX_AFTER_COMMENT",
  ]);
});

void test("restriction register parsing reads row locations and named bounds", () => {
  const { cited, problems } = registerCitations(
    [
      "## A. Summary",
      "| LC-02 | 3 | not a location |",
      "## B. Register",
      "| LC-01 | `crates/a/src/x.rs` `MAX_A`, `b_fn`; `scripts/y.mts` `limitB` | 3 |",
      "| Class | Meaning |",
      "## E. Retained limits",
      "| LC-01 | 3 | reason |",
      "## F. Other named bounds",
      "| `MAX_C` / `MAX_D` | `crates/a/src/z.rs` | 64 |",
      "| `maxE` | `scripts/w.mts` | 8 |",
    ].join("\n"),
  );
  assert.deepEqual(problems, []);
  assert.deepEqual([...cited].sort(), [
    "crates/a/src/x.rs MAX_A",
    "crates/a/src/x.rs b_fn",
    "crates/a/src/z.rs MAX_C",
    "crates/a/src/z.rs MAX_D",
    "scripts/w.mts maxE",
    "scripts/y.mts limitB",
  ]);
});
