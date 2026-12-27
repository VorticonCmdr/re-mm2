// Run from web/ after npm run wasm. A session (src/session.ts) with key and mouse events: makes a
// course in the construction kit, saves it, and races on a course. Skipped without a local install.
// KIT_SHOTS=folder keeps the pictures.
import { createServer } from "vite";
import { test, after } from "node:test";
import { readFile, readdir, stat, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { join, relative } from "node:path";
import assert from "node:assert/strict";

const root = process.env.MM2_GAME_DIR || "../../game/MM2";

test("the construction kit in the page", { skip: !existsSync(root) }, async () => {
  const vite = await createServer({
    configFile: false,
    server: { middlewareMode: true, ws: false, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true },
  });
  after(() => vite.close());

  // Just enough of a page.
  let picture = null;
  let nextFrame = null;
  const storage = new Map();
  class Element extends EventTarget {
    textContent = "";
    width = 320;
    height = 224;
    clientWidth = 640;
    clientHeight = 448;
    getContext() {
      return { putImageData: (image) => (picture = image) };
    }
    requestPointerLock() {
      document.pointerLockElement = this;
      document.dispatchEvent(new Event("pointerlockchange"));
    }
  }
  globalThis.window = new EventTarget();
  globalThis.document = Object.assign(new EventTarget(), {
    hasFocus: () => true,
    pointerLockElement: null,
    exitPointerLock() {
      this.pointerLockElement = null;
      this.dispatchEvent(new Event("pointerlockchange"));
    },
  });
  globalThis.ImageData = class {
    constructor(width, height) {
      Object.assign(this, { width, height, data: new Uint8ClampedArray(width * height * 4) });
    }
  };
  globalThis.localStorage = {
    get length() {
      return storage.size;
    },
    key: (i) => [...storage.keys()][i],
    getItem: (k) => storage.get(k) ?? null,
    setItem: (k, v) => storage.set(k, v),
    removeItem: (k) => storage.delete(k),
  };
  globalThis.AudioContext = class {
    currentTime = 0;
    destination = {};
    async resume() {}
    createGain = () => ({ gain: {}, connect() {} });
    createBuffer = (_, n) => ({ duration: 0, getChannelData: () => new Float32Array(n) });
    createBufferSource = () => ({ connect() {}, start() {}, stop() {} });
  };
  let now = 0;
  Object.defineProperty(globalThis, "performance", { value: { now: () => now }, configurable: true });
  globalThis.cancelAnimationFrame = () => {};
  globalThis.requestAnimationFrame = (f) => (nextFrame = f);
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (url) =>
    String(url).endsWith(".wasm")
      ? new Response(await readFile("wasm/mm2_web_bg.wasm"), { headers: { "content-type": "application/wasm" } })
      : realFetch(url);

  const { default: init } = await vite.ssrLoadModule("/wasm/mm2_web.js");
  const { Session } = await vite.ssrLoadModule("/src/session.ts");
  const files = new Map();
  for (const name of await readdir(root, { recursive: true })) {
    const path = join(root, name);
    if ((await stat(path)).isFile()) files.set("MM2/" + relative(root, path), await readFile(path));
  }
  const { memory } = await init();
  const canvas = new Element();
  let failure = null;
  const session = new Session(memory, canvas, { from: "browser", files }, { failed: (e) => (failure = e) });
  session.resume();

  const wait = (frames) => {
    for (let i = 0; i < frames; i++) {
      now += 1000 / 60;
      nextFrame();
      if (failure) throw failure;
    }
  };
  const event = (type, more) => Object.assign(new Event(type, { cancelable: true }), more);
  const key = (code, name = code, frames = 5) => {
    window.dispatchEvent(event("keydown", { code, key: name }));
    wait(frames);
    window.dispatchEvent(event("keyup", { code, key: name }));
    wait(25);
  };
  const shot = async (name) => {
    const { width, height, data } = picture;
    assert(data.some((v, i) => i % 4 !== 3 && v !== 0), `${name} is black`);
    if (!process.env.KIT_SHOTS) return;
    const rgb = Buffer.from(data.filter((_, i) => i % 4 !== 3));
    await writeFile(join(process.env.KIT_SHOTS, name + ".ppm"), Buffer.concat([Buffer.from(`P6 ${width} ${height} 255\n`), rgb]));
  };
  const saves = () => [...storage.keys()].filter((k) => k.includes("CONSTRUC/")).map((k) => k.replace("mm2save:", ""));
  const down = (times) => {
    for (let i = 0; i < times; i++) key("ArrowDown");
  };

  // Any key ends the videos; then the first start asks for the size of the picture.
  for (let i = 0; i < 12 && !storage.has("mm2save:nvrfile"); i++) {
    wait(120);
    key("Escape");
    key("KeyQ", "q");
  }
  wait(200);
  await shot("web_first");
  key("Enter");
  wait(200);
  await shot("web_menu");
  down(7);
  key("Enter");
  wait(200);
  await shot("web_kit");
  down(3);
  key("Enter");
  wait(200);
  await shot("web_editor");
  // The name, and a block put down with the mouse.
  key("Enter");
  wait(100);
  for (const c of "web") key("Key" + c.toUpperCase(), c);
  key("Enter");
  wait(120);
  down(1);
  key("Enter");
  wait(120);
  const move = (x, y) => document.dispatchEvent(event("mousemove", { movementX: x * 2, movementY: y * 2 }));
  const click = () => {
    canvas.dispatchEvent(event("mousedown", { buttons: 1 }));
    wait(4);
    window.dispatchEvent(event("mouseup", { buttons: 0 }));
    wait(10);
  };
  click(); // catches the mouse
  assert.equal(document.pointerLockElement, canvas);
  move(-400, -400);
  wait(5);
  move(50, 70);
  wait(5);
  await shot("web_picker");
  click();
  key("Space", " ");
  wait(100);
  click();
  await shot("web_map");
  key("Space", " ");
  wait(100);
  move(-400, -400);
  wait(5);
  move(290, 114); // USE
  wait(5);
  await shot("web_use");
  click();
  wait(200);
  await shot("web_editor_again");
  // DISK OPTIONS, SAVE.
  down(6);
  key("Enter");
  wait(200);
  down(1);
  key("Enter");
  wait(250);
  await shot("web_saved");
  const [saved] = saves();
  assert(saved, "the course is in the storage");
  const course = Buffer.from(storage.get("mm2save:" + saved), "base64");
  assert.equal(course.subarray(0, 16).toString(), "WEB             ");
  assert(![...files.keys()].some((f) => ("MM2/" + saved).toLowerCase() === f.toLowerCase()));

  // Back to the kit's menu without saving again, and a race of two on a course of the game.
  key("ArrowUp");
  key("Enter");
  wait(200);
  await shot("web_disk_left");
  key("ArrowUp");
  key("Enter");
  wait(250);
  await shot("web_leave");
  down(1);
  key("Enter");
  wait(250);
  await shot("web_kit_again");
  key("Enter");
  wait(200);
  key("Enter");
  wait(250);
  key("Enter");
  wait(300);
  for (let player = 0; player < 2; player++) {
    key("Enter");
    wait(240);
    key("ArrowUp");
    wait(60);
    key("Enter");
    wait(420);
  }
  await shot("web_choose");
  key("Enter");
  wait(300);
  await shot("web_ready");
  key("Enter");
  wait(300);
  window.dispatchEvent(event("keydown", { code: "ShiftLeft", key: "Shift" }));
  wait(200);
  await shot("web_race");
  // What the page shows buttons for: a race for two, its pause, and the way out.
  assert.deepEqual([session.screen, session.players], [1, 2]);
  key("Escape");
  assert.equal(session.screen, 2);
  key("F1");
  assert.equal(session.screen, 1);
  session.leaveRace();
  wait(120);
  assert.notEqual(session.screen, 1);
  assert.notEqual(session.screen, 2);
});
