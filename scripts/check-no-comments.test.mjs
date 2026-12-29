import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { findComments } from "./check-no-comments.mjs";

describe("findComments (Rust)", () => {
  it("detects line, doc, inner-doc, and block comments", () => {
    const source = [
      "//! module doc",
      "/// item doc",
      "fn demo() {",
      "    // inline note",
      "    let x = /* block */ 1;",
      "    let _ = x;",
      "}",
    ].join("\n");

    const found = findComments(source, ".rs");
    assert.deepEqual(
      found.map((item) => item.line),
      [1, 2, 4, 5],
    );
  });

  it("ignores URLs, raw strings, lifetimes, and slash char literals", () => {
    const source = [
      "fn clean<'a>(url: &'a str) -> (&'static str, char, &'static str) {",
      '    let raw = r##"https://example.com /* not a comment */ // still text"##;',
      '    let slash = \'/\';',
      '    let escaped = \'\\\'\';',
      '    let _ = (url, raw, escaped);',
      '    ("file:///tmp/test.html", slash, "http://localhost:3000")',
      "}",
    ].join("\n");

    assert.deepEqual(findComments(source, ".rs"), []);
  });
});

describe("findComments (TypeScript / JavaScript)", () => {
  it("detects line and block comments including inside template expressions", () => {
    const source = [
      "// header note",
      "const a = 1; /* inline */",
      "const b = `prefix ${/* nested */ a}`;",
    ].join("\n");

    const found = findComments(source, ".ts");
    assert.deepEqual(
      found.map((item) => item.line),
      [1, 2, 3],
    );
  });

  it("ignores URLs inside single, double, and template strings", () => {
    const source = [
      'const u1 = "https://example.com/a//b";',
      "const u2 = 'file:///tmp/*glob*';",
      "const u3 = `http://localhost:3000/${u1}`;",
    ].join("\n");

    assert.deepEqual(findComments(source, ".ts"), []);
  });
});
