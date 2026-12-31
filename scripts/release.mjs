#!/usr/bin/env node
// Release helpers for the release workflow:
//   node scripts/release.mjs check [tag]   # verify the tag matches Cargo.toml and nsh.json
//   node scripts/release.mjs body  [tag]   # print the GitHub Release body from CHANGELOG.md
// `tag` defaults to the GITHUB_REF_NAME environment variable.
//
// The release notes are the section of CHANGELOG.md whose heading is the
// version (`# v1.2.3` or `# 1.2.3`; legacy tags such as `26.beta-2` use
// their own `# 26.beta-2` heading). When CHANGELOG.md has no section for
// the version, `body` falls back to a link to the release.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

/** Reads `file` under the repository root. */
function read(file) {
  return readFileSync(join(ROOT, file), "utf8");
}

/** Whether the `# heading` line names `version` (`v` prefix optional). */
function headingMatches(line, version) {
  const match = /^#\s+(.+?)\s*$/.exec(line);
  if (!match) return false;
  const text = match[1].trim();
  return text === version || text === `v${version}`;
}

/**
 * The release notes for `version` from `markdown` (CHANGELOG.md): the lines
 * under its heading up to the next `# ` heading, trimmed. `null` when there
 * is no section or it is empty.
 */
export function changelogNotes(markdown, version) {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const start = lines.findIndex((line) => headingMatches(line, version));
  if (start < 0) return null;
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => /^#\s/.test(line));
  const body = (end < 0 ? rest : rest.slice(0, end)).join("\n").trim();
  return body.length > 0 ? body : null;
}

/** The versions in `Cargo.toml` (`[package]`) and `nsh.json`, or `null` when absent. */
export function versions() {
  const lines = read("Cargo.toml").replace(/\r\n?/g, "\n").split("\n");
  const packageStart = lines.findIndex((line) => /^\s*\[package\]\s*$/.test(line));
  let cargoVersion = null;
  if (packageStart >= 0) {
    for (const line of lines.slice(packageStart + 1)) {
      if (/^\s*\[/.test(line)) break;
      const match = /^\s*version\s*=\s*"([^"]+)"/.exec(line);
      if (match) {
        cargoVersion = match[1];
        break;
      }
    }
  }
  const nshVersion = JSON.parse(read("nsh.json")).version ?? null;
  return { cargo: cargoVersion, nsh: nshVersion };
}

/** The version a tag expects: the tag without a leading `v`. */
export function tagVersion(tag) {
  return tag.startsWith("v") ? tag.slice(1) : tag;
}

/** Whether `tag` is a release tag (`v<major>.<minor>.<patch>[-<prerelease>]`). */
export function isValidTag(tag) {
  return /^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$/.test(tag);
}

/** The release body for `tag`: its CHANGELOG.md section, or a fallback link. */
export function releaseNotes(markdown, tag) {
  const notes = changelogNotes(markdown, tagVersion(tag));
  if (notes) return notes;
  return `See the commits in [\`${tag}\`](https://github.com/fhrk78/harness/releases/tag/${tag}).`;
}

/** The tag given on the command line, else `GITHUB_REF_NAME`. */
function tagArg(arg) {
  return arg ?? process.env.GITHUB_REF_NAME ?? "";
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [command, arg] = process.argv.slice(2);
  const tag = tagArg(arg);
  if (command === "check") {
    if (!isValidTag(tag)) {
      console.error(
        `Invalid release tag: ${tag} (expected v<major>.<minor>.<patch>[-<prerelease>])`,
      );
      process.exit(1);
    }
    const expected = tagVersion(tag);
    const { cargo, nsh } = versions();
    if (cargo !== expected || nsh !== expected) {
      console.error(
        `${tag} expects version ${expected}, but Cargo.toml has ${cargo} and nsh.json has ${nsh}`,
      );
      process.exit(1);
    }
    console.log(`${tag} matches version ${expected}`);
  } else if (command === "body") {
    console.log(releaseNotes(read("CHANGELOG.md"), tag));
  } else {
    console.error("usage: release.mjs <check|body> [tag]");
    process.exit(2);
  }
}
