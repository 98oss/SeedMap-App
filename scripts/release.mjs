// Bumps SeedMap's version everywhere it's written, then commits and tags it.
//
//   npm run release -- 0.2.0
//   git push --follow-tags
//
// Pushing the tag starts .github/workflows/release.yml, which builds and signs
// the installers into a draft release. Write RELEASE_NOTES.md first: its text is
// what the app shows under "What's new".

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const version = process.argv[2]?.replace(/^v/, "");
if (!version || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error("Usage: npm run release -- <version>   e.g. npm run release -- 0.2.0");
  process.exit(1);
}

const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const tag = `v${version}`;
if (git("tag", "--list", tag)) {
  console.error(`Tag ${tag} already exists.`);
  process.exit(1);
}

// The tag is what gets built, so code that isn't committed yet would be left out
// of the release while its notes still describe it. Only the notes may be pending.
const pending = git("status", "--porcelain", "--untracked-files=all")
  .split("\n")
  .filter((l) => l && !l.endsWith("RELEASE_NOTES.md") && !l.endsWith("tsconfig.tsbuildinfo"));
if (pending.length > 0) {
  console.error(`Commit these first, or they won't be in ${tag}:\n${pending.map((l) => `  ${l}`).join("\n")}`);
  process.exit(1);
}

const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
if (!newer(version, conf.version)) {
  console.error(`${version} isn't newer than the current version ${conf.version}; the updater only offers newer versions.`);
  process.exit(1);
}

function newer(a, b) {
  const pa = a.split("-")[0].split(".").map(Number);
  const pb = b.split("-")[0].split(".").map(Number);
  for (let i = 0; i < 3; i++) if (pa[i] !== pb[i]) return pa[i] > pb[i];
  return a.includes("-") ? false : b.includes("-");
}

function edit(path, fn) {
  const before = readFileSync(path, "utf8");
  const after = fn(before);
  if (after === before) throw new Error(`Couldn't find the version in ${path}`);
  writeFileSync(path, after);
}

// Replace only the first "version" key: the package's own, not a dependency's.
const firstVersion = (s) => s.replace(/("version":\s*")[^"]+(")/, `$1${version}$2`);
edit("package.json", firstVersion);
edit("src-tauri/tauri.conf.json", firstVersion);
edit("package-lock.json", (s) =>
  firstVersion(s).replace(/("packages":\s*\{\s*"":\s*\{[^}]*?"version":\s*")[^"]+(")/, `$1${version}$2`),
);
edit("Cargo.toml", (s) => s.replace(/(\[workspace\.package\][^[]*?version\s*=\s*")[^"]+(")/, `$1${version}$2`));
execFileSync("cargo", ["update", "--workspace", "--offline"], { stdio: "inherit" });

const files = ["package.json", "package-lock.json", "src-tauri/tauri.conf.json", "Cargo.toml", "Cargo.lock", "RELEASE_NOTES.md"];
git("add", ...files);
git("commit", "-m", `Release ${tag}`);
git("tag", "-a", tag, "-m", `SeedMap ${version}`);
console.log(`\nCommitted and tagged ${tag}. Push it to build the release:\n\n  git push --follow-tags\n`);
