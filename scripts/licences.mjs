// Collects the licences of everything that ships in the app into
// public/licences.json, which the About page shows. Run: npm run licences
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const texts = [];
const packages = [];

function add(name, version, licence, url, folder) {
  const files = existsSync(folder)
    ? readdirSync(folder).filter((f) => /^(licen[cs]e|copying|notice|unlicense|ofl)/i.test(f))
    : [];
  const found = [];
  for (const file of files) {
    let text;
    try {
      text = readFileSync(join(folder, file), "utf8").replace(/\r\n/g, "\n").trim();
    } catch {
      continue; // Some crates keep their licences in a folder.
    }
    let index = texts.indexOf(text);
    if (index < 0) index = texts.push(text) - 1;
    found.push(index);
  }
  packages.push({ name, version, licence: licence ?? "See text", url: url ?? null, texts: found });
}

// JavaScript: the runtime dependencies and theirs.
const seen = new Set();
function visit(name, from) {
  let folder = null;
  for (let at = from; at.length >= root.length; at = dirname(at)) {
    const candidate = join(at, "node_modules", name);
    if (existsSync(candidate)) {
      folder = candidate;
      break;
    }
  }
  if (!folder || seen.has(folder)) return;
  seen.add(folder);
  const info = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
  const url = typeof info.repository === "string" ? info.repository : info.repository?.url;
  const clean = url?.replace(/^git\+/, "").replace(/\.git$/, "");
  add(info.name, info.version, info.license, clean?.startsWith("https://") ? clean : null, folder);
  for (const dependency of Object.keys(info.dependencies ?? {})) visit(dependency, folder);
}
const project = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
for (const name of Object.keys(project.dependencies)) visit(name, root);

// Rust: everything linked into the Windows build, without build tools and tests.
const metadata = JSON.parse(
  execFileSync(
    "cargo",
    ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"],
    { cwd: join(root, "src-tauri"), maxBuffer: 1 << 28 },
  ).toString(),
);
const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
const linked = new Set();
const queue = [metadata.resolve.root];
while (queue.length) {
  const id = queue.pop();
  if (linked.has(id)) continue;
  linked.add(id);
  for (const { pkg, dep_kinds } of nodes.get(id).deps) {
    if (dep_kinds.some(({ kind }) => kind === null)) queue.push(pkg);
  }
}
for (const crate of metadata.packages) {
  if (!linked.has(crate.id) || crate.id === metadata.resolve.root) continue;
  add(crate.name, crate.version, crate.license, crate.repository, dirname(crate.manifest_path));
}

packages.sort((a, b) => a.name.localeCompare(b.name));
mkdirSync(join(root, "public"), { recursive: true });
writeFileSync(join(root, "public", "licences.json"), JSON.stringify({ packages, texts }));
const without = packages.filter((p) => p.texts.length === 0).length;
console.log(`${packages.length} packages, ${texts.length} different texts, ${without} without a text`);
const kinds = {};
for (const p of packages) kinds[p.licence] = (kinds[p.licence] ?? 0) + 1;
console.log(kinds);
