// Run from web/ after npm run wasm. The browser build must play exactly what the core mixes, at the
// original's speed. Skipped without a local install.
import { createServer } from "vite";
import { test, after } from "node:test";
import { readFile, readdir, stat } from "node:fs/promises";
import { existsSync } from "node:fs";
import { join, relative } from "node:path";
import assert from "node:assert/strict";

const vite = await createServer({
  configFile: false,
  server: { middlewareMode: true, ws: false, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
after(() => vite.close());

/** Just enough Web Audio to see what is played when. */
const contexts = [];
globalThis.AudioContext = class {
  currentTime = 0;
  state = "suspended";
  destination = {};
  played = [];
  constructor({ sampleRate }) {
    this.sampleRate = sampleRate;
    contexts.push(this);
  }
  async resume() {
    this.state = "running";
  }
  createGain() {
    return (this.gain = { gain: { value: 1 }, connect() {} });
  }
  createBuffer(channels, frames, rate) {
    const data = Array.from({ length: channels }, () => new Float32Array(frames));
    return { frames, rate, data, getChannelData: (c) => data[c] };
  }
  createBufferSource() {
    const context = this;
    return {
      connect() {},
      start(at) {
        context.played.push({ at, buffer: this.buffer, source: this });
      },
      stop() {
        this.stopped = true;
      },
    };
  }
};

const { AudioSink, CdPlayer } = await vite.ssrLoadModule("/src/audio.ts");
const wasm = await vite.ssrLoadModule("/wasm/mm2_web.js");
await wasm.default({ module_or_path: await readFile("wasm/mm2_web_bg.wasm") });

test("chunks follow each other without gaps, and a full queue drops some", async () => {
  const sink = new AudioSink(15873);
  await sink.start();
  const ctx = contexts.at(-1);
  for (let i = 0; i < 600; i++) {
    ctx.currentTime = i / 60;
    sink.play(new Int16Array(15873 / 60).fill(16384));
  }
  assert.equal(ctx.sampleRate, 15873);
  assert.equal(ctx.played.length, 600);
  assert.equal(ctx.played[0].buffer.data[0][0], 0.5);
  for (let i = 1; i < 600; i++) {
    const { at, buffer } = ctx.played[i - 1];
    assert(Math.abs(ctx.played[i].at - at - buffer.frames / 15873) < 1e-9);
  }
  for (let i = 0; i < 100; i++) sink.play(new Int16Array(265));
  assert(ctx.played.length < 620);
});

test("the CD plays the asked sectors, and stops", async () => {
  const image = new Int16Array((2352 / 2) * 400).map((_, i) => (i / 1176) | 0);
  const cd = new CdPlayer(new Blob([image]));
  await cd.start();
  const ctx = contexts.at(-1);
  cd.update([1, 1, 100, 300, 160]);
  await new Promise((done) => setTimeout(done, 50));
  assert.equal(ctx.sampleRate, 44100);
  assert.equal(ctx.gain.gain.value, 160 / 255);
  assert.equal(Math.round(ctx.played[0].buffer.data[0][0] * 32768), 100);
  cd.update([1, 0, 100, 300, 160]);
  assert(ctx.played.every((p) => p.source.stopped));
});

const root = process.env.MM2_GAME_DIR || "../../game/MM2";
// A browser gives the files of a picked folder with its name in front.
for (const folder of ["", "MM2/"]) test(`a session in the browser build, files in "${folder}"`, { skip: !existsSync(root) }, async () => {
  const game = new wasm.Game();
  for (const name of await readdir(root, { recursive: true })) {
    const path = join(root, name);
    if ((await stat(path)).isFile()) game.add_file(folder + relative(root, path), await readFile(path));
  }
  // Tick, control bits, scan code.
  const script = process.env.SOUND_SCRIPT
    ? (await readFile(process.env.SOUND_SCRIPT, "utf8")).trim().split("\n").map((l) => l.split(" ").map(Number))
    : [[600, 0, 0]];
  const out = [];
  for (let t = 0; t < script.at(-1)[0]; t++) {
    for (const [at, bits, key] of script) {
      if (at !== t) continue;
      game.set_input(bits, 0, 0, 0);
      if (key) game.type_key(key, 0);
    }
    game.step();
    out.push(game.take_audio());
  }
  const samples = out.reduce((n, pcm) => n + pcm.length, 0);
  assert.equal(game.sample_rate(), 15873);
  assert(Math.abs(samples / game.sample_rate() - out.length / game.steps_per_second()) < 0.001);
  assert(out.some((pcm) => pcm.some((s) => s !== 0)));
  if (process.env.SOUND_REFERENCE) {
    const reference = await readFile(process.env.SOUND_REFERENCE);
    const mine = Buffer.concat(out.map((pcm) => Buffer.from(pcm.buffer, pcm.byteOffset, pcm.byteLength)));
    assert.equal(Buffer.compare(mine, reference), 0);
  }
});
