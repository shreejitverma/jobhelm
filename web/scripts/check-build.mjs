// Fails the build if the page would break its own rules: no inline code, nothing from other sites,
// no data: assets (the Content-Security-Policy blocks them), and no demo data.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { extname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const dist = fileURLToPath(new URL("../dist/", import.meta.url));
const files = readdirSync(dist, { recursive: true })
  .map((name) => join(dist, name))
  .filter((path) => statSync(path).isFile());
const problems = [];
const sizes = new Map();

for (const path of files) {
  const name = relative(dist, path);
  const kind = extname(path);
  const bytes = readFileSync(path);
  const total = sizes.get(kind) ?? { files: 0, raw: 0, gzip: 0 };
  sizes.set(kind, {
    files: total.files + 1,
    raw: total.raw + bytes.length,
    gzip: total.gzip + gzipSync(bytes).length,
  });
  if (![".html", ".css", ".js"].includes(kind)) continue;

  const text = bytes.toString("utf8");
  if (/harbourlight|createMockServer/i.test(text)) problems.push(`${name} contains demo data`);
  if (kind === ".html") {
    if (/<script(?![^>]*\ssrc=)[^>]*>/i.test(text)) problems.push(`${name} has an inline script`);
    if (/<style|\sstyle=|\son\w+=/i.test(text))
      problems.push(`${name} has inline styles or handlers`);
    if (/(?:src|href)="(?:https?:)?\/\//i.test(text)) problems.push(`${name} loads another site`);
  }
  if (kind === ".css") {
    if (/url\(["']?(?:https?:)?\/\//i.test(text)) problems.push(`${name} loads another site`);
    if (/url\(["']?data:/i.test(text)) problems.push(`${name} has a data: asset`);
  }
}

for (const [kind, { files: count, raw, gzip }] of sizes) {
  const kb = (bytes) => `${(bytes / 1024).toFixed(1)} KB`;
  console.log(`${kind || "other"}: ${count} files, ${kb(raw)}, ${kb(gzip)} gzipped`);
}
if (problems.length > 0) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("Build checks passed: no inline code, no other sites, no demo data.");
