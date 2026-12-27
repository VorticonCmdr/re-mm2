// Run from web/ after npm run wasm. Finding the game files, the server's game/ folder, and gamepads.
import { createServer } from "vite";
import { test, after } from "node:test";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { request } from "node:http";
import { createServer as createNetServer } from "node:net";
import assert from "node:assert/strict";
import { zipSync } from "fflate";

const root = await mkdtemp(join(tmpdir(), "mm2-"));
const cue = 'FILE "mm2.BIN" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n';
const big = (64 << 20) + 5;
for (const [path, data] of Object.entries({
  "MM2/_MM2_.EXE": "program",
  "MM2/MAPS/1PLMAPS/ATTIC1": "map",
  "MM2/.hidden.EXE": "no",
  "secret.key": "no",
  "cd/mm2.cue": cue,
  "cd/mm2.BIN": Buffer.alloc(big, 7),
})) {
  await mkdir(join(root, path, ".."), { recursive: true });
  await writeFile(join(root, path), data);
}
process.env.MM2_GAME_DIR = root;
const port = await new Promise((done) => {
  const probe = createNetServer().listen(0, "127.0.0.1", () => {
    const free = probe.address().port;
    probe.close(() => done(free));
  });
});
const server = await createServer({ server: { host: "127.0.0.1", port, strictPort: true, ws: false, hmr: false }, logLevel: "error" });
await server.listen();
const files = await server.ssrLoadModule("/src/files.ts");
after(async () => {
  await server.close();
  await rm(root, { recursive: true });
});

const realFetch = globalThis.fetch;
globalThis.fetch = (url, options) => realFetch(new URL(url, `http://127.0.0.1:${port}`), options);

test("the game comes from the server's folder, the CD in parts", async () => {
  const parts = [];
  const found = await files.fromServer((part) => parts.push(part));
  assert.deepEqual([...found.files.keys()].sort(), ["MM2/MAPS/1PLMAPS/ATTIC1", "MM2/_MM2_.EXE", "cd/mm2.cue"]);
  assert.equal(new TextDecoder().decode(found.files.get("MM2/_MM2_.EXE")), "program");
  assert.equal(parts.at(-1), 1);
  assert.equal(found.cd.image.size, big);
  const end = new Uint8Array(await found.cd.image.slice(big - 3, big + 100).arrayBuffer());
  assert.deepEqual([...end], [7, 7, 7]);
});

test("the server gives nothing to other pages, and only listed files", async () => {
  const status = (path, headers) =>
    new Promise((done) =>
      request({ port, host: "127.0.0.1", path, headers }, (res) => (res.resume(), done(res.statusCode))).end(),
    );
  const mine = { "X-MM2": "viewer" };
  assert.equal(await status("/__mm2/files", mine), 200);
  assert.equal(await status("/__mm2/files", { ...mine, Host: "192.168.1.5:5175" }), 200);
  assert.equal(await status("/__mm2/files", {}), 404);
  assert.equal(await status("/__mm2/files", { ...mine, Host: "evil.example" }), 404);
  assert.equal(await status("/__mm2/files", { ...mine, Origin: "http://evil.example" }), 404);
  assert.equal(await status("/__mm2/pack/0000", mine), 404);
  assert.equal(await status("/__mm2/99/0/1", mine), 404);
  assert.equal(await status("/__mm2/../package.json", mine), 404);
});

test("a .zip works like a folder, and mistakes are explained", async () => {
  const text = (s) => new TextEncoder().encode(s);
  const full = Object.fromEntries(
    ["_MM2_.EXE", "GRFS/A.PCX", "MAPS/A.WRD", "MUSIC/A.MUS", "PRESENT/A.PCX", "SPRITES/A.PCX", "DATA/A.DAT"].map((p) => ["Games/MM2/" + p, text("x")]),
  );
  const given = (o) => files.fromPlayer([{ path: "mm2.zip", data: new Blob([zipSync(o)]) }], () => {});
  const good = await given({ ...full, "cd/mm2.cue": text(cue), "cd/MM2.bin": text("disc") });
  assert.equal(files.problem(good), null);
  assert.equal(good.cd.image.size, 4);
  assert.equal(files.find(good, "PRESENT/A.PCX").length, 1);
  delete full["Games/MM2/MAPS/A.WRD"];
  assert.match(files.problem(await given(full)), /Missing: MAPS/);
  assert.match(files.problem(await given({ "a.txt": text("x") })), /no _MM2_\.EXE/);
  assert.match(files.problem(await given({ "mm2.cue": text(cue), "mm2.bin": text("d") })), /only the CD/);
  await assert.rejects(files.fromPlayer([{ path: "a.zip", data: new Blob(["nothing"]) }], () => {}), /cannot be opened/);
});

test("gamepads use the menus as keys and race as joysticks", async () => {
  globalThis.window = new EventTarget();
  const pad = { connected: true, axes: [0, 0], buttons: Array.from({ length: 16 }, () => ({ pressed: false })) };
  Object.defineProperty(globalThis, "navigator", { value: { getGamepads: () => [pad, null] }, configurable: true });
  const { Controls } = await server.ssrLoadModule("/src/input.ts");
  const held = new Set();
  let [screen, typed, stick] = [0, [], 0];
  const controls = new Controls({
    set_key: (code, down) => (down ? held.add(code) : held.delete(code)),
    set_input: (first) => (stick = first),
    type_key: (code) => typed.push(code),
    set_mouse() {},
    wants_mouse: () => false,
    screen: () => screen,
    players: () => 1,
  });
  pad.axes[1] = 1;
  pad.buttons[0].pressed = true;
  controls.latch();
  controls.latch();
  assert(held.size === 2 && held.has(0x1c) && held.has(0xb0));
  assert.deepEqual(typed, [0x1c]);
  // The race begins: the same button accelerates.
  screen = 1;
  controls.latch();
  assert.equal(held.size, 0);
  assert.equal(stick & 0x10, 0x10);
  // The results open while it is still down: it must not confirm them.
  screen = 0;
  controls.latch();
  assert(!held.has(0x1c));
  pad.buttons[0].pressed = false;
  controls.latch();
  pad.buttons[0].pressed = true;
  controls.latch();
  assert(held.has(0x1c));
  pad.buttons[0].pressed = false;
  pad.axes[1] = 0;

  const key = (type, code, more) =>
    window.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), { code, key: code, ...more }));
  screen = 1;
  typed = [];
  key("keydown", "ArrowUp");
  controls.latch();
  assert.equal(stick, 0x10);
  key("keydown", "Escape");
  key("keydown", "Escape", { repeat: true });
  assert.deepEqual(typed, [1]);
  assert.equal(key("keydown", "KeyR", { metaKey: true }), true);
  window.dispatchEvent(new Event("blur"));
  controls.latch();
  assert.equal(held.size, 0);
  assert.equal(stick, 0);
});
