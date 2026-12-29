import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const IGNORED_DIRS = new Set([".git", "target", "node_modules", "dist"]);
const SCAN_ROOTS = ["crates", "browser/playwright-runner/src", "scripts"];
const SUPPORTED_EXTENSIONS = new Set([".rs", ".ts", ".js", ".mjs"]);

function isIdentChar(ch) {
  return (
    (ch >= "a" && ch <= "z") ||
    (ch >= "A" && ch <= "Z") ||
    (ch >= "0" && ch <= "9") ||
    ch === "_"
  );
}

function trySkipRustRawString(source, index, lineRef) {
  let cursor = index;
  if (
    (source[cursor] === "b" || source[cursor] === "c") &&
    source[cursor + 1] === "r"
  ) {
    cursor += 2;
  } else if (source[cursor] === "r") {
    cursor += 1;
  } else {
    return -1;
  }

  if (index > 0 && isIdentChar(source[index - 1])) {
    return -1;
  }

  let hashes = 0;
  while (cursor < source.length && source[cursor] === "#") {
    hashes += 1;
    cursor += 1;
  }

  if (source[cursor] !== '"') {
    return -1;
  }

  cursor += 1;
  const closing = '"' + "#".repeat(hashes);
  while (cursor < source.length) {
    if (source.startsWith(closing, cursor)) {
      return cursor + closing.length;
    }
    if (source[cursor] === "\n") {
      lineRef.line += 1;
    }
    cursor += 1;
  }

  return source.length;
}

function trySkipRustCharLiteral(source, index) {
  if (source[index] !== "'") {
    return -1;
  }

  const next = source[index + 1];
  if (next === undefined || next === "\n") {
    return -1;
  }

  if (next === "\\") {
    let cursor = index + 2;
    while (cursor < source.length && source[cursor] !== "\n") {
      if (source[cursor] === "'" && cursor > index + 2) {
        return cursor + 1;
      }
      cursor += 1;
    }
    return -1;
  }

  if (source[index + 2] === "'") {
    return index + 3;
  }

  return -1;
}

function skipQuotedString(source, index, quote, lineRef) {
  let cursor = index + 1;
  while (cursor < source.length) {
    const ch = source[cursor];
    if (ch === "\\") {
      if (source[cursor + 1] === "\n") {
        lineRef.line += 1;
      }
      cursor += 2;
      continue;
    }
    if (ch === "\n") {
      lineRef.line += 1;
    }
    if (ch === quote) {
      return cursor + 1;
    }
    cursor += 1;
  }
  return source.length;
}

function scanSourceRange(source, isRust, startIndex, stopOnClosingBrace, lineRef, violations) {
  let i = startIndex;
  let braceDepth = 0;

  while (i < source.length) {
    const ch = source[i];
    const next = source[i + 1];

    if (ch === "\n") {
      lineRef.line += 1;
      i += 1;
      continue;
    }

    if (stopOnClosingBrace) {
      if (ch === "{") {
        braceDepth += 1;
        i += 1;
        continue;
      }
      if (ch === "}") {
        if (braceDepth === 0) {
          return i + 1;
        }
        braceDepth -= 1;
        i += 1;
        continue;
      }
    }

    if (isRust) {
      const rawEnd = trySkipRustRawString(source, i, lineRef);
      if (rawEnd !== -1) {
        i = rawEnd;
        continue;
      }
      if (ch === '"') {
        i = skipQuotedString(source, i, '"', lineRef);
        continue;
      }
      const charEnd = trySkipRustCharLiteral(source, i);
      if (charEnd !== -1) {
        i = charEnd;
        continue;
      }
    } else {
      if (ch === '"' || ch === "'") {
        i = skipQuotedString(source, i, ch, lineRef);
        continue;
      }
      if (ch === "`") {
        i += 1;
        while (i < source.length) {
          const tplCh = source[i];
          if (tplCh === "\\") {
            if (source[i + 1] === "\n") {
              lineRef.line += 1;
            }
            i += 2;
            continue;
          }
          if (tplCh === "\n") {
            lineRef.line += 1;
            i += 1;
            continue;
          }
          if (tplCh === "$" && source[i + 1] === "{") {
            i = scanSourceRange(source, false, i + 2, true, lineRef, violations);
            continue;
          }
          if (tplCh === "`") {
            i += 1;
            break;
          }
          i += 1;
        }
        continue;
      }
    }

    if (ch === "/" && next === "/") {
      const lineStart = lineRef.line;
      const lineEnd = source.indexOf("\n", i);
      const snippet = (lineEnd === -1 ? source.slice(i) : source.slice(i, lineEnd)).trim();
      violations.push({ line: lineStart, snippet });
      i = lineEnd === -1 ? source.length : lineEnd;
      continue;
    }

    if (ch === "/" && next === "*") {
      const lineStart = lineRef.line;
      let cursor = i + 2;
      let depth = 1;
      while (cursor < source.length && depth > 0) {
        if (source[cursor] === "\n") {
          lineRef.line += 1;
        }
        if (isRust && source[cursor] === "/" && source[cursor + 1] === "*") {
          depth += 1;
          cursor += 2;
          continue;
        }
        if (source[cursor] === "*" && source[cursor + 1] === "/") {
          depth -= 1;
          cursor += 2;
          continue;
        }
        cursor += 1;
      }
      const rawSnippet = source.slice(i, Math.min(cursor, i + 60)).replace(/\s+/g, " ").trim();
      violations.push({ line: lineStart, snippet: rawSnippet });
      i = cursor;
      continue;
    }

    i += 1;
  }

  return i;
}

export function findComments(source, extension) {
  const isRust = extension === ".rs";
  const lineRef = { line: 1 };
  const violations = [];
  scanSourceRange(source, isRust, 0, false, lineRef, violations);
  return violations;
}

function collectSourceFiles(dirPath, results) {
  if (!fs.existsSync(dirPath)) {
    return;
  }

  for (const entry of fs.readdirSync(dirPath, { withFileTypes: true })) {
    if (IGNORED_DIRS.has(entry.name)) {
      continue;
    }

    const fullPath = path.join(dirPath, entry.name);
    if (entry.isDirectory()) {
      collectSourceFiles(fullPath, results);
    } else if (entry.isFile() && SUPPORTED_EXTENSIONS.has(path.extname(entry.name))) {
      results.push(fullPath);
    }
  }
}

export function checkWorkspace(rootDir) {
  const files = [];
  for (const relRoot of SCAN_ROOTS) {
    collectSourceFiles(path.join(rootDir, relRoot), files);
  }
  files.sort();

  const allViolations = [];
  for (const filePath of files) {
    const content = fs.readFileSync(filePath, "utf8");
    const violations = findComments(content, path.extname(filePath));
    for (const violation of violations) {
      allViolations.push({
        file: path.relative(rootDir, filePath),
        line: violation.line,
        snippet: violation.snippet,
      });
    }
  }

  return { filesChecked: files.length, violations: allViolations };
}

const isMain =
  process.argv[1] !== undefined &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);

if (isMain) {
  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const { filesChecked, violations } = checkWorkspace(repoRoot);

  if (violations.length > 0) {
    process.stderr.write(
      `Found ${violations.length} disallowed code comment(s). Remove comments and express intent through code or docs/:\n`,
    );
    for (const violation of violations) {
      process.stderr.write(`  ${violation.file}:${violation.line}: ${violation.snippet}\n`);
    }
    process.exitCode = 1;
  } else {
    process.stdout.write(`No code comments found across ${filesChecked} source files.\n`);
  }
}
