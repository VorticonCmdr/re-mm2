import { createServer } from "vite";
import { test, after } from "node:test";
import { readFile, readdir, open, stat } from "node:fs/promises";
import { join } from "node:path";
import { existsSync } from "node:fs";
import assert from "node:assert/strict";
const vite = await createServer({
  configFile: false,
  server: { middlewareMode: true, ws: false, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
after(() => vite.close());
const { TrackDocument, region, line, rectangle } = await vite.ssrLoadModule("/src/editor/model.ts");
const { entries, documentFor, pairedZip, importTracks, memorySource } =
  await vite.ssrLoadModule("/src/editor/library.ts");
const { readFiles } = await vite.ssrLoadModule("/src/viewer/files.ts");
const wasm = await vite.ssrLoadModule("/wasm/mm2_web.js");
await wasm.default({ module_or_path: await readFile("wasm/mm2_web_bg.wasm") });

test("column-major words, high bits, stale picture bytes and invalid directions survive editing", () => {
  const map = Uint8Array.of(7, 2, 9, 2, 0, 1, 1, 0, 2, 0, 3, 0, 7, 255, 1, 7, 3, 8, 2, 1);
  const cpu = Uint8Array.of(2, 2, 3, 2, 88, 99, 66, 33, 99, 255, 33, 0);
  const d = new TrackDocument(false, map, cpu);
  assert.equal(d.read(0, "art"), 256);
  assert.equal(d.read(d.index(1, 0), "art"), 2);
  d.paint(2, "art", 275);
  d.paint(2, "art", 379);
  d.paint(0, "surface", 18);
  d.paint(1, "cpu", 64);
  d.commit("stroke");
  const expected = map.slice();
  expected[8] = 123;
  expected[9] = 1;
  expected[12] = 18;
  const expectedCPU = cpu.slice();
  expectedCPU[9] = 64;
  assert.deepEqual(d.export(), expected);
  assert.deepEqual(d.export("cpu"), expectedCPU);
  assert.equal(d.changed("map"), 3);
  assert.equal(d.changed("cpu"), 1);
  d.history();
  assert.deepEqual(d.export(), map);
  assert.deepEqual(d.export("cpu"), cpu);
  assert.equal(d.unexported, false);
  d.history(true);
  assert.deepEqual(d.export(), expected);
  d.markExported("map");
  assert.ok(d.unexported);
  d.markExported("cpu");
  assert.ok(!d.unexported);
  d.paint(0, "cpu", 1);
  d.cancel();
  assert.ok(!d.unexported);
  d.reset();
  assert.deepEqual(d.export(), map);
  d.history();
  assert.deepEqual(d.export(), expected);
});
test("bounded drawing, flood fill and malformed imports", () => {
  const map = new Uint8Array(4 + 4 * 15);
  map[1] = 5;
  map[3] = 3;
  const d = new TrackDocument(false, map);
  for (const p of line({ x: 2, y: 0 }, { x: 2, y: 2 })) d.paint(d.index(p.x, p.y), "art", 4);
  assert.equal(region(d, { x: 1, y: 2 }, "art").length, 6);
  assert.equal(rectangle({ x: 3, y: 9 }, { x: 1, y: 8 }).length, 6);
  assert.throws(() => new TrackDocument(false, map.subarray(1)));
  assert.throws(() => new TrackDocument(false, map, Uint8Array.of(0, 1, 0, 1, 1, 1)));
  assert.throws(() => new TrackDocument(true, map));
});
async function load(dir) {
  const sources = [];
  for (const path of await readdir(dir, { recursive: true })) {
    const full = join(dir, path),
      s = await stat(full);
    if (s.isFile())
      sources.push({
        path,
        size: s.size,
        async read(start, end) {
          const f = await open(full, "r");
          try {
            const buf = new Uint8Array(end - start);
            await f.read(buf, 0, buf.length, start);
            return buf;
          } finally {
            await f.close();
          }
        },
      });
  }
  return (await readFiles(sources)).library;
}
const root = process.env.MM2_GAME_DIR || "../../game/MM2";
const disc = process.env.MM2_CD_DIR || "../../game/cd";
async function verify(lib) {
  const all = entries(lib);
  let maps = 0,
    dirs = 0,
    courses = 0;
  for (const e of all) {
    const d = documentFor(e),
      b = lib.get(e.asset.path);
    assert.deepEqual(d.export(), b, e.asset.path);
    if (d.course) {
      courses++;
      const p = d.index(4, 4);
      d.paint(p, "art", 0);
      d.commit("start");
      assert.equal(
        d
          .export()
          .subarray(27, 652)
          .filter((x) => x === 0).length,
        1,
      );
      assert.deepEqual(d.export().subarray(652), b.subarray(652));
      d.history();
      assert.deepEqual(d.export(), b);
      d.changeSettings({ ...d.settings, name: "TEST" });
      assert.deepEqual(d.export().subarray(16), b.subarray(16));
      d.history();
      assert.deepEqual(d.export(), b);
      continue;
    }
    maps++;
    const i = d.index(3, 5);
    d.paint(i, "art", d.read(i, "art") ^ 1);
    d.paint(i, "surface", d.read(i, "surface") ^ 1);
    if (e.cpuPath) {
      dirs++;
      const cpu = lib.get(e.cpuPath);
      assert.deepEqual(d.export("cpu"), cpu, e.cpuPath);
      d.paint(i, "cpu", d.read(i, "cpu") === 32 ? 0 : 32);
      d.commit("all");
      assert.equal(d.changed("cpu"), 1);
      const [copy] = await importTracks([memorySource("track.zip", pairedZip(e))]);
      assert.deepEqual(copy.doc.export(), d.export());
      assert.deepEqual(copy.doc.export("cpu"), d.export("cpu"));
      assert.equal(copy.cpuPath, e.cpuPath);
    } else d.commit("map");
    assert.equal(d.changed("map"), 2);
    d.history();
    assert.deepEqual(d.export(), b);
    if (e.cpuPath) assert.deepEqual(d.export("cpu"), lib.get(e.cpuPath));
  }
  assert.equal(maps, 51);
  assert.equal(dirs, 45);
  return courses;
}
test(
  "installed WRD, CPU and Construction Kit files round-trip exactly",
  { skip: !existsSync(root) },
  async () => assert.equal(await verify(await load(root)), 4),
);
test(
  "disc archive and 50 extra CD courses round-trip exactly",
  { skip: !existsSync(disc) },
  async () => assert.equal(await verify(await load(disc)), 54),
);

test("one-drag loops follow the DOS route checker and maintain the saved length", async () => {
  const { circuit, HEADER, BLOCKS } = await vite.ssrLoadModule("/src/editor/model.ts");
  const pixels = 320 * 1056;
  const bytes = new Uint8Array(HEADER + Math.ceil(pixels / 255) * 2);
  bytes.fill(5, BLOCKS, BLOCKS + 625);
  bytes[0x28c] = 1;
  bytes[22] = 77;
  bytes[19] = 5;
  bytes[20] = 5;
  for (let p = HEADER + 1, left = pixels; p < bytes.length; p += 2, left -= 255)
    bytes[p] = Math.min(left, 255);
  const d = new TrackDocument(true, bytes);
  assert.equal(d.route, 0);
  circuit(d, { x: 18, y: 15 }, { x: 8, y: 5 });
  d.commit("Circuit");
  assert.equal(d.route, 40);
  assert.deepEqual([...d.export().slice(22, 24)], [40, 0]);
  d.paint(d.index(8, 8), "art", 5);
  d.commit("Break");
  assert.equal(d.route, -2);
  assert.deepEqual([...d.export().slice(22, 24)], [255, 255]);
  d.history();
  assert.equal(d.route, 40);
  d.history();
  assert.deepEqual(d.export(), bytes);
  d.paint(d.index(0, 5), "art", 1);
  assert.equal(d.commit("Border"), false);
  assert.throws(() => d.changeSettings({ ...d.settings, grip: 0 }));
  d.changeSettings({ ...d.settings, name: "BEND", speed: 120, weather: 2 });
  assert.equal(d.settings.name, "BEND");
  assert.equal(d.settings.speed, 120);
  assert.deepEqual(d.export().slice(21), bytes.slice(21));
  d.reset();
  assert.deepEqual(d.export(), bytes);
});

test("steering encodes clockwise directions and the coast flag", async () => {
  const { steering } = await vite.ssrLoadModule("/src/editor/model.ts");
  const center = { x: 2, y: 2 };
  for (const [x, y, id] of [
    [2, 1, 1],
    [3, 1, 5],
    [3, 2, 9],
    [2, 3, 17],
    [1, 2, 25],
    [1, 1, 29],
  ]) {
    assert.equal(steering(center, { x, y }, false), id);
    assert.equal(steering(center, { x, y }, true), id + 32);
  }
});

test("standalone files take priority and reject mismatched companions", async () => {
  const raw = Uint8Array.of(0, 1, 0, 1, 73, 0, 2, 9);
  const cpu = Uint8Array.of(0, 1, 0, 1, 0, 17);
  const [entry] = await importTracks([memorySource("test.wrd", raw), memorySource("test", cpu)]);
  assert.equal(entry.asset.path, "MAPS/TEST.WRD");
  assert.deepEqual(entry.doc.export("cpu"), cpu);
  await assert.rejects(importTracks([memorySource("test.wrd", raw), memorySource("other", cpu)]));
  await assert.rejects(importTracks([memorySource("test.wrd", raw), memorySource("test", raw)]));
});
