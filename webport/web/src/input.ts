// Keyboard, gamepads, touch buttons and mouse → what the game reads: held keys by scan code, typed keys,
// the two joysticks (`crate::platform::Controls` has the bits) and mouse movement.

/** What is on the screen, see `Game.screen`. */
export const SCREEN = { menu: 0, race: 1, paused: 2, kit: 3, demo: 4, intro: 5, test: 6 } as const;

const STICK = { left: 0x04, right: 0x08, accelerate: 0x10, brake: 0x40, select: 0x80 } as const;

// Scan codes of the keys the game reads; keys with the prefix E0 are 0x60 higher.
const SCAN_CODES: Record<string, number> = {
  Escape: 0x01, Minus: 0x0c, Equal: 0x0d, Backspace: 0x0e, Tab: 0x0f, BracketLeft: 0x1a, BracketRight: 0x1b,
  Enter: 0x1c, ControlLeft: 0x1d, Semicolon: 0x27, Quote: 0x28, Backquote: 0x29, ShiftLeft: 0x2a,
  Backslash: 0x2b, Comma: 0x33, Period: 0x34, Slash: 0x35, ShiftRight: 0x36, AltLeft: 0x38, Space: 0x39,
  F1: 0x3b, F2: 0x3c, Numpad8: 0x48, Numpad4: 0x4b, Numpad6: 0x4d, Numpad2: 0x50, Numpad3: 0x51,
  Delete: 0xb3, NumpadEnter: 0x7c, ControlRight: 0x7d, ArrowUp: 0xa8, ArrowLeft: 0xab, ArrowRight: 0xad,
  ArrowDown: 0xb0,
};
[..."1234567890"].forEach((c, i) => (SCAN_CODES["Digit" + c] = 0x02 + i));
[..."QWERTYUIOP"].forEach((c, i) => (SCAN_CODES["Key" + c] = 0x10 + i));
[..."ASDFGHJKL"].forEach((c, i) => (SCAN_CODES["Key" + c] = 0x1e + i));
[..."ZXCVBNM"].forEach((c, i) => (SCAN_CODES["Key" + c] = 0x2c + i));

/** Keys that also type something, as DOS (scan code, character). Characters come without a scan code. */
const TYPED: Record<string, [number, number]> = {
  Enter: [0x1c, 0x0d], NumpadEnter: [0x1c, 0x0d], Escape: [0x01, 0x1b], F1: [0x3b, 0],
  Backspace: [0x0e, 0x08], Delete: [0x53, 0x7f],
};

/** The game's side of all this. */
export interface InputSink {
  set_key(scancode: number, down: boolean): void;
  set_input(p0: number, p1: number, p2: number, p3: number): void;
  set_mouse(dx: number, dy: number, left: boolean, right: boolean): void;
  type_key(scancode: number, ascii: number): void;
  wants_mouse(): boolean;
  screen(): number;
  players(): number;
}

type Buttons = Record<"up" | "down" | "left" | "right" | "a" | "b" | "start" | "back", boolean>;

function readPad(p: Gamepad): Buttons {
  const down = (...buttons: number[]) => buttons.some((b) => p.buttons[b]?.pressed);
  return {
    left: p.axes[0] < -0.5 || down(14),
    right: p.axes[0] > 0.5 || down(15),
    up: p.axes[1] < -0.5 || down(12),
    down: p.axes[1] > 0.5 || down(13),
    a: down(0, 7),
    b: down(1, 2, 6),
    start: down(9),
    back: down(8),
  };
}
export const gamepads = (): Gamepad[] =>
  [...(navigator.getGamepads?.() ?? [])].filter((p) => p !== null && p.connected).slice(0, 2) as Gamepad[];

/** All keys, from wherever they come. */
export class Controls {
  /** Off while the page itself wants the keys. */
  enabled = true;
  /** What the touch buttons hold, as key names. */
  touch = new Set<string>();
  private held = new Set<string>();
  /** Keys that gamepads and touch buttons hold. */
  private virtual = new Set<string>();
  private screen = 0;
  /** Gamepad buttons that were down when a menu opened: they count after they were let go. */
  private stale = new Set<string>();
  private listeners = new AbortController();

  constructor(private game: InputSink) {
    const { signal } = this.listeners;
    window.addEventListener("keydown", (e) => this.keyDown(e), { signal });
    window.addEventListener("keyup", (e) => this.release(e.code), { signal });
    window.addEventListener("blur", () => this.releaseAll(), { signal });
  }

  detach(): void {
    this.listeners.abort();
  }

  private keyDown(e: KeyboardEvent): void {
    // Cmd and Alt belong to the browser and the page, also reload and zoom with Ctrl.
    if (!this.enabled || e.metaKey || (e.altKey && e.code !== "AltLeft")) return;
    if (e.ctrlKey && ["KeyR", "Equal", "Minus", "Digit0"].includes(e.code)) return;
    // A key that was pressed for the page.
    if (e.repeat && !this.held.has(e.code)) return e.preventDefault();
    if (this.press(e.code, e.key, e.repeat)) e.preventDefault();
  }

  /** Press a key; `key` is its character. Returns whether the game knows it. */
  press(code: string, key = "", repeat = false): boolean {
    const scan = SCAN_CODES[code];
    if (scan !== undefined) this.game.set_key(scan, true);
    this.held.add(code);
    // Held down, Escape would pause a race and leave it at once.
    if (repeat && (code === "Escape" || code === "F1")) return true;
    const typed = TYPED[code] ?? (key.length === 1 ? [0, key.charCodeAt(0) & 0xff] : null);
    if (typed) this.game.type_key(typed[0], typed[1]);
    return scan !== undefined || typed !== null;
  }

  release(code: string): void {
    const scan = SCAN_CODES[code];
    if (scan !== undefined) this.game.set_key(scan, false);
    this.held.delete(code);
  }

  releaseAll(): void {
    this.touch.clear();
    this.virtual.clear();
    for (const code of [...this.held]) this.release(code);
  }

  /** Call before each step of the game. */
  latch(): void {
    const screen = this.game.screen();
    const racing = screen === SCREEN.race;
    const pads = gamepads().map(readPad);
    const down = new Set(
      pads.flatMap((p, i) => (Object.keys(p) as (keyof Buttons)[]).filter((b) => p[b]).map((b) => i + b)),
    );
    if (screen !== this.screen && !racing) this.stale = new Set(down);
    this.screen = screen;
    for (const b of this.stale) if (!down.has(b)) this.stale.delete(b);
    const pressed = (button: keyof Buttons) => pads.some((p, i) => p[button] && !this.stale.has(i + button));

    // The menus know keys only.
    const wanted = new Set(this.touch);
    const want = (button: keyof Buttons, code: string) => pressed(button) && wanted.add(code);
    if (racing) want("start", "Escape");
    else if (screen === SCREEN.paused) {
      want("start", "F1");
      want("a", "F1");
      want("back", "Escape");
    } else {
      want("up", "ArrowUp");
      want("down", "ArrowDown");
      want("left", "ArrowLeft");
      want("right", "ArrowRight");
      want("a", "Enter");
      want("start", "Enter");
      want("b", "Escape");
    }
    // This one screen wants P or Q; both do the same here.
    if (screen === SCREEN.test && wanted.delete("Enter")) wanted.add("KeyQ");
    for (const code of this.virtual) if (!wanted.has(code)) this.release(code);
    for (const code of wanted) if (!this.virtual.has(code)) this.press(code);
    this.virtual = wanted;

    const [first = 0, second = 0] = pads.map(
      (p) =>
        (p.left ? STICK.left : 0) |
        (p.right ? STICK.right : 0) |
        (p.a ? STICK.accelerate : 0) |
        (p.b ? STICK.brake : 0) |
        (p.start ? STICK.select : 0),
    );
    this.game.set_input(first | this.arrows(), second, 0, 0);
  }

  /** The arrow keys stand for the first joystick, which always works in a race for one. */
  private arrows(): number {
    const down = (...codes: string[]) => codes.some((c) => this.held.has(c));
    // With more players, Z and X steer one of the others.
    const alone = this.game.players() < 2;
    return (
      (down("ArrowLeft") ? STICK.left : 0) |
      (down("ArrowRight") ? STICK.right : 0) |
      (down("ArrowUp") || (alone && down("KeyZ")) ? STICK.accelerate : 0) |
      (down("ArrowDown") || (alone && down("KeyX")) ? STICK.brake : 0) |
      (down("Enter", "Space") ? STICK.select : 0)
    );
  }
}

/** The mouse for the construction kit. A click on the picture locks it there; a finger moves it too. */
export class KitMouse {
  enabled = true;
  private dx = 0;
  private dy = 0;
  private buttons = 0;
  /** Frames for which Escape stays down after the browser used it to release the mouse. */
  private escape = 0;
  /** Frames for which a tap holds the button. */
  private tap = 0;
  private finger: { id: number; x: number; y: number; since: number; way: number } | null = null;
  private listeners = new AbortController();

  constructor(private canvas: HTMLCanvasElement, private game: InputSink) {
    const { signal } = this.listeners;
    canvas.addEventListener("mousedown", (e) => {
      if (document.pointerLockElement === canvas) this.buttons = e.buttons;
      else if (game.wants_mouse() && !this.finger) void canvas.requestPointerLock();
    }, { signal });
    window.addEventListener("mouseup", (e) => (this.buttons = document.pointerLockElement ? e.buttons : 0), { signal });
    canvas.addEventListener("contextmenu", (e) => e.preventDefault(), { signal });
    document.addEventListener("mousemove", (e) => {
      if (document.pointerLockElement === canvas) this.move(e.movementX, e.movementY);
    }, { signal });
    document.addEventListener("pointerlockchange", () => {
      if (document.pointerLockElement || !document.hasFocus() || !this.enabled || !game.wants_mouse()) return;
      this.buttons = 0;
      this.escape = 8;
      game.type_key(0x01, 0x1b);
      game.set_key(0x01, true);
    }, { signal });

    canvas.addEventListener("pointerdown", (e) => {
      if (e.pointerType !== "touch" || !game.wants_mouse()) return;
      e.preventDefault();
      this.finger = { id: e.pointerId, x: e.clientX, y: e.clientY, since: e.timeStamp, way: 0 };
    }, { signal });
    // Not on touchstart: the browser would make a mouse click out of a tap.
    canvas.addEventListener("touchend", (e) => game.wants_mouse() && e.preventDefault(), { signal });
    window.addEventListener("pointermove", (e) => {
      const f = this.finger;
      if (f?.id !== e.pointerId) return;
      const [x, y] = [e.clientX - f!.x, e.clientY - f!.y];
      Object.assign(f!, { x: e.clientX, y: e.clientY, way: f!.way + Math.abs(x) + Math.abs(y) });
      this.move(x * 1.5, y * 1.5);
    }, { signal });
    window.addEventListener("pointerup", (e) => {
      if (this.finger?.id !== e.pointerId) return;
      if (this.finger.way < 12 && e.timeStamp - this.finger.since < 350) this.tap = 5;
      this.finger = null;
    }, { signal });
    window.addEventListener("pointercancel", () => (this.finger = null), { signal });
  }

  detach(): void {
    this.listeners.abort();
  }

  /** By so many pixels of the page. */
  private move(x: number, y: number): void {
    this.dx += (x * this.canvas.width) / this.canvas.clientWidth;
    this.dy += (y * this.canvas.height) / this.canvas.clientHeight;
  }

  /** Call before each step of the game. */
  latch(): void {
    if (this.escape > 0 && --this.escape === 0) this.game.set_key(0x01, false);
    if (!this.game.wants_mouse() && document.pointerLockElement === this.canvas) document.exitPointerLock();
    const [x, y] = [Math.trunc(this.dx), Math.trunc(this.dy)];
    this.dx -= x;
    this.dy -= y;
    if (this.tap > 0) this.tap--;
    this.game.set_mouse(x, y, (this.buttons & 1) !== 0 || this.tap > 0, (this.buttons & 2) !== 0);
  }
}
