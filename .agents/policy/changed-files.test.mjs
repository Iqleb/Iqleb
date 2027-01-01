import { test } from "node:test";
import assert from "node:assert/strict";
import {
  isFrontendRelevant,
  isRustRelevant,
  protectedFileReason,
} from "./changed-files.mjs";

test("isRustRelevant matches .rs files and Rust-toolchain-affecting manifests", () => {
  for (const path of [
    "core/src/lib.rs",
    "xtask/src/main.rs",
    "Cargo.toml",
    "core/Cargo.toml",
    "Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    ".cargo/config",
    ".cargo/config.toml",
  ]) {
    assert.ok(isRustRelevant(path), `${path} should be Rust-relevant`);
  }
});

test("isRustRelevant does not match unrelated files", () => {
  for (const path of ["src/App.tsx", "docs/ci.md", "package.json", "README.md"]) {
    assert.ok(!isRustRelevant(path), `${path} should not be Rust-relevant`);
  }
});

test("isFrontendRelevant matches .ts/.tsx files and frontend-toolchain-affecting manifests", () => {
  for (const path of [
    "src/App.tsx",
    "src/lib/util.ts",
    "package.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    "tsconfig.json",
    "tsconfig.build.json",
  ]) {
    assert.ok(isFrontendRelevant(path), `${path} should be frontend-relevant`);
  }
});

test("isFrontendRelevant does not match unrelated files", () => {
  for (const path of ["core/src/lib.rs", "Cargo.toml", "docs/ci.md"]) {
    assert.ok(!isFrontendRelevant(path), `${path} should not be frontend-relevant`);
  }
});

test("protectedFileReason protects each listed path in any letter case", () => {
  for (const path of [
    "CHANGELOG.md",
    "changelog.md",
    "Changelog.md",
    "ChangeLog.MD",
    "Cargo.lock",
    "cargo.lock",
    "CARGO.LOCK",
    "src/formats.generated.ts",
    "SRC/formats.generated.ts",
    "website/data/formats.json",
    "dev-cert/key.pem",
    "DEV-CERT/key.pem",
    "dev-cert/nested/key.pem",
    ".agents/skills/commit/SKILL.md",
    ".agents/skills/commit/skill.md",
    ".agents/skills/commit/agents/openai.yaml",
    ".claude/skills/commit/SKILL.md",
    ".claude/skills/commit/Skill.MD",
  ]) {
    assert.ok(protectedFileReason(path), `${path} should be protected`);
  }
});

test("protectedFileReason allows ordinary files and lookalikes of protected paths", () => {
  for (const path of [
    "README.md",
    "core/src/lib.rs",
    "dev-cert-backup.txt",
    "other/src/formats.generated.ts",
    "src/formats.generated.ts.bak",
    "website/data/latest.json",
    ".agents/skills/SKILL.md",
    ".agents/skills/commit/nested/SKILL.md",
    ".agents/skills/commit/agents/other.yaml",
    ".claude/skills/commit/SKILL.md.bak",
  ]) {
    assert.equal(protectedFileReason(path), "", `${path} should not be protected`);
  }
});
