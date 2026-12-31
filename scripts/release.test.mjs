import { test } from "node:test";
import assert from "node:assert/strict";
import { changelogNotes, isValidTag, releaseNotes, tagVersion, versions } from "./release.mjs";

test("changelogNotes picks the section for the version heading", () => {
  const md = [
    "# v26.2.0",
    "",
    "- one",
    "- two",
    "",
    "# 26.beta-2",
    "",
    "- old",
  ].join("\r\n");
  assert.equal(changelogNotes(md, "26.2.0"), "- one\n- two");
  assert.equal(changelogNotes(md, "26.beta-2"), "- old");
  assert.equal(changelogNotes(md, "99.0.0"), null);
  assert.equal(changelogNotes("# v1.2.3\n\n", "1.2.3"), null);
});

test("tag helpers and fallback notes", () => {
  assert.equal(tagVersion("v26.2.0"), "26.2.0");
  assert.equal(tagVersion("26.alpha-1"), "26.alpha-1");
  assert.ok(isValidTag("v26.2.0"));
  assert.ok(isValidTag("v26.3.0-beta.1"));
  assert.ok(!isValidTag("26.2.0"));
  assert.ok(!isValidTag("v26.2"));
  const fallback = releaseNotes("# v1.0.0\n\n- x\n", "v2.0.0");
  assert.ok(fallback.includes("v2.0.0"));
  assert.ok(fallback.includes("releases/tag/v2.0.0"));
});

test("versions reads Cargo.toml [package] and nsh.json", () => {
  const { cargo, nsh } = versions();
  assert.ok(cargo);
  assert.equal(cargo, nsh);
});