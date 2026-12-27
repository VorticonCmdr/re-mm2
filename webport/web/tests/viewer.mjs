// Run from web/ after npm run wasm or npm run build. No browser, HTTP, or
// extracted fixtures. The real-file cases are skipped without a local install.
import { createServer } from "vite";
import { test, after } from "node:test";
import { readFile, open, readdir, stat } from "node:fs/promises";
import { existsSync } from "node:fs";
import { join, relative } from "node:path";
import assert from "node:assert/strict";

const vite = await createServer({
  configFile: false,
  server: { middlewareMode: true, ws: false, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
after(() => vite.close());
const { readFiles } = await vite.ssrLoadModule("/src/viewer/files.ts");
const { catalog } = await vite.ssrLoadModule("/src/viewer/catalog.ts");
const wasm = await vite.ssrLoadModule("/wasm/mm2_web.js");
await wasm.default({ module_or_path: await readFile("wasm/mm2_web_bg.wasm") });

test("folder prefixes, case and empty input", async () => {
  assert.equal((await readFiles([])).library.keys().next().done, true);
  const bytes = new Uint8Array([0, 1, 0, 1, 0, 0, 0, 0]);
  const { library } = await readFiles([
    { path: "Some Folder/mm2/maps/treemap4.wrd", size: 8, read: async () => bytes },
  ]);
  const [track] = catalog(library, []);
  assert.equal(track.track.number, 0);
  assert.equal(track.name, "Raining Champ");
});
test("bad files are rejected", () => {
  assert.throws(() => wasm.viewer_pcx(new Uint8Array(32)));
  assert.throws(() => wasm.viewer_course(new Uint8Array(32)));
  assert.throws(() => wasm.viewer_film(new Uint8Array(810), "CM.ZLO"));
  assert.throws(() => wasm.viewer_song(new Uint8Array(64), 0));
});

const root = process.env.MM2_GAME_DIR || "../../game/MM2";
const disc = process.env.MM2_CD_DIR || "../../game/cd";
async function sources(dir) {
  const files = [];
  for (const name of await readdir(dir, { recursive: true })) {
    const path = join(dir, name),
      s = await stat(path);
    if (!s.isFile()) continue;
    files.push({
      path: relative(dir, path),
      size: s.size,
      async read(start, end) {
        const f = await open(path, "r");
        try {
          const data = new Uint8Array(end - start);
          await f.read(data, 0, data.length, start);
          return data;
        } finally {
          await f.close();
        }
      },
    });
  }
  return files;
}
function verify(library, audio) {
  const items = catalog(library, audio);
  assert.equal(new Set(items.map((a) => a.id)).size, items.length);
  for (const a of items) {
    const b = library.get(a.path);
    if (a.cd) continue;
    if (a.path.endsWith(".PCX")) assert.ok(wasm.viewer_pcx(b).length);
    if (a.track) assert.ok(library.has(a.track.sheet) && library.has(a.track.collision));
    if (a.kind === "Videos") assert.ok(wasm.viewer_film(b, a.path).length > 768);
    if (a.kind === "Courses") assert.equal(wasm.viewer_course(b).length, 320 * 1056);
    if (a.group === "Directions") assert.equal(b.length, 4 + 2 * b[1] * b[3]);
    if (a.chunk) {
      const { tag, index, offset } = a.chunk;
      if (tag === "SONG") assert.ok(wasm.viewer_song(b, index).some((n) => n !== 0));
      else assert.ok(wasm.viewer_sample(b.subarray(offset, offset + a.size)).length);
    }
  }
  return items;
}
test("installed game files", { skip: !existsSync(root) }, async () => {
  const { library, audio } = await readFiles(await sources(root));
  const items = verify(library, audio);
  assert.equal(items.filter((a) => a.path.endsWith(".PCX")).length, 149);
  assert.equal(items.filter((a) => a.kind === "Music").length, 21);
});
test("mixed-mode CD works on its own", { skip: !existsSync(disc) }, async () => {
  const { library, audio, warnings } = await readFiles(await sources(disc));
  assert.deepEqual(warnings, []);
  assert.equal(audio.length, 5);
  const items = verify(library, audio);
  assert.equal(items.filter((a) => a.kind === "Videos").length, 5);
  assert.equal(items.filter((a) => a.group === "CD").length, 50);
});
