// One run of the game: steps the core at its own speed, shows its pictures, plays its sound, hands it
// the input and keeps its saved data. The page around it is in main.ts.
import { Game } from "../wasm/mm2_web.js";
import { AudioSink, CdPlayer } from "./audio";
import type { GameFiles } from "./files";
import { Controls, KitMouse, SCREEN } from "./input";

/** Save keys are persisted under one localStorage namespace. */
const SAVE_PREFIX = "mm2save:";
/** After a stall, drop the backlog rather than spiral. */
const MAX_CATCHUP_MS = 200;

export interface SessionEvents {
  /** After each new picture. */
  frame?(): void;
  /** The player chose QUIT. */
  quit?(): void;
  failed?(error: unknown): void;
}

export class Session {
  readonly controls: Controls;
  readonly hasCd: boolean;
  running = false;
  private game = new Game();
  private mouse: KitMouse;
  private audio: AudioSink;
  private cd: CdPlayer | null;
  private image: ImageData | null = null;
  private stepMs: number;
  private acc = 0;
  private last = 0;
  /** Steps for which Escape is still tried, to leave a race. */
  private leaving = 0;
  /** Keys of `tap` and the steps for which they stay down. */
  private taps = new Map<string, number>();
  private request = 0;
  private ended = false;

  constructor(
    private memory: WebAssembly.Memory,
    private canvas: HTMLCanvasElement,
    files: GameFiles,
    private events: SessionEvents = {},
  ) {
    const { game } = this;
    restoreSaves(game);
    for (const [path, bytes] of files.files) game.add_file(path, bytes);
    this.hasCd = !!files.cd && game.insert_cd(files.cd.cue, files.cd.image.size);
    this.cd = this.hasCd ? new CdPlayer(files.cd!.image) : null;
    this.audio = new AudioSink(game.sample_rate());
    this.stepMs = 1000 / game.steps_per_second();
    const now = new Date();
    game.set_clock(now.getHours(), now.getMinutes(), now.getSeconds());
    this.controls = new Controls(game);
    this.mouse = new KitMouse(canvas, game);
  }

  get screen(): number {
    return this.game.screen();
  }
  get players(): number {
    return this.game.players();
  }
  get silent(): boolean {
    return this.audio.blocked;
  }
  set volume(volume: number) {
    this.audio.volume = volume;
    if (this.cd) this.cd.volume = volume;
  }

  /** Start or go on. Inside a click or key press, which the browsers want before any sound. */
  resume(): void {
    if (this.ended) return;
    this.unblock();
    if (this.running) return;
    this.running = this.controls.enabled = this.mouse.enabled = true;
    this.last = performance.now();
    this.request = requestAnimationFrame(this.frame);
  }

  unblock(): void {
    void this.audio.start();
    void this.cd?.start();
  }

  /** Stand still, whatever is on the screen. */
  pause(): void {
    if (!this.running) return;
    this.running = this.controls.enabled = this.mouse.enabled = false;
    cancelAnimationFrame(this.request);
    this.controls.releaseAll();
    void this.audio.pause();
    void this.cd?.pause();
  }

  /** Over for good. */
  stop(): void {
    if (this.ended) return;
    this.pause();
    this.ended = true;
    this.controls.detach();
    this.mouse.detach();
    void this.audio.close();
    void this.cd?.close();
    // Not from inside of a step.
    setTimeout(() => {
      try {
        this.game.free();
      } catch {
        // It broke in the middle of a step.
      }
    });
  }

  /** Back to the menus, as with Escape twice. */
  leaveRace(): void {
    this.leaving = 300;
  }

  /** Run through the intro without showing it: the game itself has no key for that. */
  skipIntro(): void {
    for (let i = 0; i < 20_000 && this.screen === SCREEN.intro; i++) {
      this.game.step();
      this.game.take_audio();
    }
  }

  /** One short press of a key. */
  tap(code: string, key = ""): void {
    this.controls.press(code, key);
    this.taps.set(code, 5);
  }

  private step(): void {
    if (this.leaving > 0) {
      // A race cannot be paused in its first moments, so it is tried again.
      if (this.screen !== SCREEN.race && this.screen !== SCREEN.paused) this.leaving = 0;
      else if (--this.leaving % 12 === 0) this.controls.press("Escape");
      else this.controls.release("Escape");
    }
    for (const [code, left] of this.taps) {
      if (left > 0) this.taps.set(code, left - 1);
      else {
        this.taps.delete(code);
        this.controls.release(code);
      }
    }
    this.controls.latch();
    this.mouse.latch();
    this.game.step();
  }

  private frame = () => {
    try {
      this.advance();
    } catch (error) {
      this.stop();
      this.events.failed?.(error);
      return;
    }
    if (this.game.has_quit()) {
      this.stop();
      this.events.quit?.();
    } else if (this.running) this.request = requestAnimationFrame(this.frame);
  };

  private advance(): void {
    const { game, canvas } = this;
    // The game and its sound run at the original's own rate, whatever the display's.
    const now = performance.now();
    this.acc = Math.min(this.acc + (now - this.last), MAX_CATCHUP_MS);
    this.last = now;
    let stepped = false;
    while (this.acc >= this.stepMs) {
      this.step();
      this.acc -= this.stepMs;
      stepped = true;
    }
    this.audio.play(game.take_audio());
    this.cd?.update(game.cd_output());

    const [w, h] = [game.width(), game.height()];
    if (!stepped || !w || !h) return;
    if (!this.image || canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      this.image = new ImageData(w, h);
    }
    // The memory can move when it grows, so the view is never kept.
    this.image.data.set(new Uint8ClampedArray(this.memory.buffer, game.rgba_ptr(), game.rgba_len()));
    canvas.getContext("2d")!.putImageData(this.image, 0, 0);
    persistSaves(game);
    this.events.frame?.();
  }
}

function restoreSaves(game: Game): void {
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      const text = key?.startsWith(SAVE_PREFIX) ? localStorage.getItem(key) : null;
      if (text != null) game.put_save(key!.slice(SAVE_PREFIX.length), Uint8Array.from(atob(text), (c) => c.charCodeAt(0)));
    }
  } catch (e) {
    console.warn("The saved data cannot be read:", e);
  }
}

/** Mirror any newly written save slots out to localStorage (base64). */
function persistSaves(game: Game): void {
  for (const key of game.take_saves().split("\n")) {
    if (!key) continue;
    const data = game.save_data(key);
    try {
      if (data) localStorage.setItem(SAVE_PREFIX + key, btoa(Array.from(data, (b) => String.fromCharCode(b)).join("")));
      else localStorage.removeItem(SAVE_PREFIX + key);
    } catch (e) {
      console.warn("The browser does not save:", e);
    }
    // A course written to a drive is a file for the player.
    const file = /^[A-Z]:\/MM2CDAT\/(.+)$/.exec(key);
    if (data && file) offerFile(file[1], data);
  }
}

function offerFile(name: string, data: Uint8Array): void {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([new Uint8Array(data)]));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10_000);
}
