// Writes the licenses of every package that ends up in the built page to standard output, as JSON.
// scripts/licenses.py uses it.
// It asks Vite what it really puts in, so a package that is only used for building is left out.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const root = fileURLToPath(new URL("..", import.meta.url));
const used = new Set();
const use = (file) => {
  // A few lines that the bundler adds to join modules.
  if (file.includes("rolldown/runtime")) used.add(join(root, "node_modules", "rolldown"));
  const found = /^.*node_modules\/(?:@[^/]+\/)?[^/?]+(?=\/)/.exec(file.replaceAll("\\", "/"));
  if (found) used.add(found[0].replace("\0", ""));
};
const collect = {
  name: "collect-packages",
  generateBundle(_, bundle) {
    for (const each of Object.values(bundle)) {
      for (const file of Object.keys(each.modules ?? {})) use(file);
      // Fonts and other files that are copied as they are.
      for (const file of each.originalFileNames ?? []) use(join(root, file));
    }
    // Styles are put together before Vite sees them, so their imports are read here.
    for (const file of [...this.getModuleIds()].filter((id) => /\.css$/.test(id))) {
      for (const [, name] of readFileSync(file, "utf8").matchAll(/@import\s+"([^."][^"]*)"/g)) {
        use(join(root, "node_modules", name, "/"));
      }
    }
  },
};
await build({ root, logLevel: "silent", build: { write: false }, plugins: [collect] });

const entries = [...used]
  .filter((folder) => existsSync(join(folder, "package.json")))
  .map((folder) => {
    const { name, version, license } = JSON.parse(
      readFileSync(join(folder, "package.json"), "utf8"),
    );
    const file = readdirSync(folder).find((each) => /^licen[cs]e(\.(md|txt))?$/i.test(each));
    if (!file) throw new Error(`${name} has no license file. Look for its license by hand.`);
    return {
      title: `${name} ${version} (${license})`,
      text: readFileSync(join(folder, file), "utf8"),
    };
  });
entries.sort((a, b) => (a.title < b.title ? -1 : 1));
console.log(JSON.stringify(entries));
