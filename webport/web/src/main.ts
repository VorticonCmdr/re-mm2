// The page around the game: finds the game files, shows the start, pause and help screens, and the
// buttons for the window, sound and touch. The game itself runs in session.ts.
import {
  ArrowBigDown, ArrowBigLeft, ArrowBigRight, ArrowBigUp, Disc3, FileArchive, FolderOpen, Gamepad2, Images,
  Keyboard, LogOut, Maximize, Minimize, Pause, Play, Route, RotateCcw, Settings, SkipForward, Volume2, VolumeX, X,
  type IconNode,
} from "lucide";
import init from "../wasm/mm2_web.js";
import * as library from "./files";
import type { GameFiles, Given } from "./files";
import { gamepads, SCREEN } from "./input";
import { Session } from "./session";
import { $, btn, el, icon } from "./viewer/ui";
import { logo, pcx } from "./viewer/render";

type State = "loading" | "setup" | "ready" | "playing" | "paused" | "ended";
type Child = Node | string;

const app = $("#app");
const card = $("#card");
const hint = $("#hint");
const rail = $("#rail");
const touch = $("#touch");
const screen = $<HTMLCanvasElement>("#screen");
const glow = $<HTMLCanvasElement>("#glow").getContext("2d")!;
const typing = $<HTMLInputElement>("#typing");
const folderInput = $<HTMLInputElement>("#folder");
const filesInput = $<HTMLInputElement>("#files");
const helpDialog = $<HTMLDialogElement>("#controls");
const settingsDialog = $<HTMLDialogElement>("#settings");

// ---- the player's choices for this page

const PREFS = "mm2ui";
const prefs = { volume: 0.8, muted: false, picture: "sharp", glow: true, races: 0 };
try {
  Object.assign(prefs, JSON.parse(localStorage.getItem(PREFS) ?? "{}"));
} catch {
  // Damaged or forbidden: the defaults.
}
function savePrefs() {
  app.dataset.picture = prefs.picture;
  app.dataset.glow = prefs.glow ? "on" : "off";
  if (session) session.volume = prefs.muted ? 0 : prefs.volume;
  soundButton.replaceChildren(icon(prefs.muted ? VolumeX : Volume2, 21));
  label(soundButton, prefs.muted ? "Sound on (Alt+M)" : "Sound off (Alt+M)");
  layout();
  try {
    localStorage.setItem(PREFS, JSON.stringify(prefs));
  } catch {
    // Not kept.
  }
}

// ---- small helpers

let state: State = "loading";
let session: Session | null = null;
let game: GameFiles | null = null;
let memory: WebAssembly.Memory;

function show(next: State, ...content: Child[]) {
  state = next;
  app.dataset.state = next;
  card.replaceChildren(...content);
  if (next !== "playing") say();
  layout();
  card.querySelector<HTMLElement>(".primary")?.focus({ preventScroll: true });
}
function box(className: string, ...children: Child[]) {
  const node = el("div", className);
  node.append(...children);
  return node;
}
function button(text: string, shape: IconNode, fn: () => void, className = "") {
  const b = btn(text, shape, fn, text);
  b.removeAttribute("title");
  b.className = className;
  return b;
}
function link(text: string, shape: IconNode, href: string) {
  const a = el("a", "button", text);
  a.href = href;
  a.prepend(icon(shape));
  return a;
}
function label(b: HTMLElement, text: string) {
  b.title = text;
  b.setAttribute("aria-label", text);
}
const keys = (...names: string[]) => names.map((n) => el("kbd", "", n));
/** Keys and what they do, for the hint line. */
function tip(text: string, ...names: string[]) {
  const s = el("span");
  s.append(...keys(...names), text);
  return s;
}

let hintTimer = 0;
/** Show the hint line; without content it goes away. `ms` 0: until the next one. */
function say(ms = 0, ...content: Child[]) {
  clearTimeout(hintTimer);
  hint.replaceChildren(...content);
  if (ms) hintTimer = window.setTimeout(() => hint.replaceChildren(), ms);
}

// ---- finding the game files

async function boot() {
  show("loading", el("p", "", "Loading…"));
  const [wasm, found] = await Promise.all([init(), findFiles()]);
  memory = wasm.memory;
  if (found) ready(found);
  else setup();
}

async function findFiles(): Promise<GameFiles | null> {
  try {
    const found = await library.fromServer(progressCard("Loading the game"));
    if (found && !library.problem(found)) return found;
  } catch (e) {
    console.warn(e);
  }
  const kept = await library.remembered();
  return kept && !library.problem(kept) ? kept : null;
}

function progressCard(text: string): (part: number) => void {
  let bar: HTMLProgressElement | null = null;
  return (part) => {
    if (!bar) {
      bar = el("progress");
      bar.setAttribute("aria-label", text);
      show("loading", el("p", "", text), bar);
    }
    bar.value = part;
  };
}

/** Ask for the files. A game that already runs waits. */
function setup(error = "") {
  const warning = el("div", "warn", error);
  warning.setAttribute("role", "alert");
  show(
    "setup",
    el("h1", "", game ? "Choose other game files" : "Bring your own Micro Machines 2"),
    el("p", "", "You need the files of the DOS game. Choose the folder it is installed in, or drop the folder or a .zip of it anywhere on this page. With the CD image (.bin and .cue) inside you also get the music."),
    ...(error ? [warning] : []),
    box(
      "row",
      button("Choose game folder", FolderOpen, () => folderInput.click(), "primary"),
      button("Choose a .zip", FileArchive, () => filesInput.click()),
      ...(game ? [button("Back", X, () => (session ? pause() : ready(game!)))] : []),
    ),
    el("small", "", "The files stay in this browser and are here again next time. Nothing is uploaded."),
  );
}

async function take(given: Given[]) {
  if (!given.length) return;
  closeDialogs();
  session?.pause();
  const progress = progressCard("Reading your files");
  progress(0);
  try {
    const found = await library.fromPlayer(given, progress);
    // Only the CD, for a game that is already here.
    if (game && found.cd && library.problem(found)) Object.assign(found, { files: game.files });
    const wrong = library.problem(found);
    if (wrong) return setup(wrong);
    ready(found);
    void library.remember(found);
  } catch (e) {
    setup(e instanceof Error ? e.message : "These files cannot be read.");
  }
}

for (const input of [folderInput, filesInput])
  input.addEventListener("change", () => {
    const given = [...(input.files ?? [])].map((f) => ({ path: f.webkitRelativePath || f.name, data: f }));
    input.value = "";
    void take(given);
  });

let dragDepth = 0;
const dragging = (by: number) => {
  dragDepth = Math.max(0, dragDepth + by);
  app.classList.toggle("dropping", dragDepth > 0);
};
window.addEventListener("dragenter", (e) => e.dataTransfer?.types.includes("Files") && dragging(1));
window.addEventListener("dragleave", (e) => e.dataTransfer?.types.includes("Files") && dragging(-1));
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", (e) => {
  e.preventDefault();
  dragging(-dragDepth);
  if (state !== "loading" && e.dataTransfer)
    library.dropped(e.dataTransfer.items).then(take, () => setup("The dropped files cannot be read."));
});

// ---- start, pause, end

/** The start screen, with pictures out of the player's own files. */
function ready(files: GameFiles) {
  session?.stop();
  session = null;
  game = files;
  let title: HTMLElement = el("h1", "", "Micro Machines 2");
  try {
    const picture = pcx(library.find(files, "PRESENT/PBACK.PCX")!);
    Object.assign(screen, { width: 320, height: 224 });
    screen.getContext("2d")!.drawImage(picture, 0, 0);
    drawGlow();
    title = logo(library.find(files, "PRESENT/CARGRP2.PCX")!);
    title.className = "logo";
    title.setAttribute("role", "img");
    title.setAttribute("aria-label", "Micro Machines 2 Turbo Tournament");
  } catch (e) {
    console.warn("No start picture:", e);
  }
  show(
    "ready",
    title,
    button("Play", Play, play, "primary big"),
    ...(files.cd ? [] : [el("small", "", "No CD image found: sound effects and songs play, CD music does not.")]),
    box(
      "row links",
      button("Controls", Gamepad2, openHelp),
      button("Settings", Settings, openSettings),
      link("Asset viewer", Images, "./viewer.html"),
      link("Track editor", Route, "./editor.html"),
    ),
  );
}
card.addEventListener("click", (e) => state === "ready" && e.target === card && play());

function play() {
  if (!game) return;
  session?.stop();
  shown = -1;
  try {
    session = new Session(memory, screen, game, { frame: onFrame, quit: ended, failed });
  } catch (e) {
    return failed(e);
  }
  savePrefs();
  resume();
}

function resume() {
  if (!session) return;
  show("playing");
  session.resume();
  screen.focus({ preventScroll: true });
  wake();
  void keepAwake();
}

function pause(reason = "Paused") {
  if (!session || state === "ready" || state === "ended") return;
  session.pause();
  const racing = session.screen === SCREEN.race || session.screen === SCREEN.paused;
  const stack = box("stack", button("Resume", Play, resume, "primary"));
  if (racing) stack.append(button("Leave race", LogOut, () => (session?.leaveRace(), resume())));
  stack.append(
    button("Controls", Gamepad2, openHelp),
    button("Settings", Settings, openSettings),
  );
  show("paused", el("h1", "", reason), stack);
}

function ended() {
  session = null;
  show(
    "ended",
    el("h1", "", "Thanks for playing"),
    el("p", "", "Your drivers, records and tracks are saved in this browser."),
    button("Play again", RotateCcw, play, "primary"),
  );
}

function failed(error: unknown) {
  console.error(error);
  session = null;
  const text = el("small", "", String(error));
  show(
    "ended",
    el("h1", "", "The game stopped with an error"),
    el("p", "", "What the game had saved is still there."),
    button("Reload", RotateCcw, () => location.reload(), "primary"),
    text,
  );
}

document.addEventListener("visibilitychange", () => {
  if (document.hidden && state === "playing") pause();
});
window.addEventListener("blur", () => {
  if (state === "playing" && session?.screen === SCREEN.race) pause();
});
window.addEventListener("beforeunload", (e) => {
  // Ctrl is a key of the game, and Ctrl+W closes the page.
  if (state === "playing" && session?.screen === SCREEN.race) e.preventDefault();
});

let lock: WakeLockSentinel | null = null;
async function keepAwake() {
  if (!lock || lock.released) lock = (await navigator.wakeLock?.request("screen").catch(() => null)) ?? null;
}

// ---- while the game runs

let shown = -1;
let frames = 0;
function onFrame() {
  if (!session) return;
  if (frames++ % 4 === 0) drawGlow();
  if (screen.width !== laidOut[0] || screen.height !== laidOut[1]) layout();
  const now = session.screen;
  if (now === shown) return;
  const before = shown;
  shown = now;
  app.classList.toggle("kit", now === SCREEN.kit);
  touchButtons(now);
  const fingers = app.classList.contains("fingers");
  const press = (code: string) => () => (session?.tap(code), screen.focus());
  if (now === SCREEN.intro) {
    say(0, button("Skip intro", SkipForward, skipIntro));
  } else if (now === SCREEN.test) {
    say(0, "The game checks how your monitor changes pictures. That does not matter here.", button("Continue", Play, press("KeyQ"), "primary"));
  } else if (before === SCREEN.intro || before === SCREEN.test) {
    if (!fingers) say(7000, tip("choose", "↑", "↓"), tip("OK", "Enter"), tip("back", "Esc"));
    else say();
  } else if (now === SCREEN.paused) {
    say(
      0,
      "Race paused",
      button(fingers ? "Continue" : "Continue (F1)", Play, press("F1"), "primary"),
      button(fingers ? "Leave race" : "Leave race (Esc)", LogOut, press("Escape")),
    );
  } else if (now === SCREEN.kit) {
    if (fingers) say(9000, "Drag on the picture to move the pointer, tap to click.");
    else say(9000, "Click the picture to use the mouse.", tip("lets go of it", "Esc"));
  } else if (now === SCREEN.race && before !== SCREEN.paused && session.players === 1 && !fingers && prefs.races < 3) {
    prefs.races++;
    savePrefs();
    say(8000, tip("steer", "←", "→"), tip("accelerate", "↑"), tip("brake", "↓"), tip("pause", "Esc"));
  } else if (before !== -1) say();
}

function skipIntro() {
  if (state !== "playing" || !session || session.screen !== SCREEN.intro) return;
  session.skipIntro();
  screen.focus({ preventScroll: true });
}

const saver = matchMedia("(prefers-reduced-motion: reduce)");
function drawGlow() {
  if (prefs.glow && !(saver.matches && state === "playing")) glow.drawImage(screen, 0, 0, 32, 22);
}

/** As large as the window allows, on whole pixels of the display. */
let laidOut = [0, 0];
function layout() {
  const [w, h] = (laidOut = [screen.width, screen.height]);
  const ratio = devicePixelRatio || 1;
  const { clientWidth, clientHeight } = app;
  const portrait = app.classList.contains("fingers") && clientHeight > clientWidth;
  let scale = Math.min((clientWidth * ratio) / w, (clientHeight * ratio) / h);
  // Lines of a TV only look even if all are equally high.
  if (prefs.picture === "tv" && scale >= 2) scale = Math.floor(scale);
  const [width, height] = [Math.floor(w * scale), Math.floor(h * scale)];
  const left = Math.floor((clientWidth * ratio - width) / 2);
  const top = Math.floor((clientHeight * ratio - height) / (portrait && state === "playing" ? 4 : 2));
  const frame = $("#frame");
  frame.style.cssText = `left:${left / ratio}px;top:${top / ratio}px;width:${width / ratio}px;height:${height / ratio}px`;
  frame.style.setProperty("--line", scale / ratio + "px");
}
new ResizeObserver(layout).observe(app);

let idleTimer = 0;
/** The pointer moved: show it and the window buttons for a moment. */
function wake() {
  app.classList.remove("idle");
  clearTimeout(idleTimer);
  idleTimer = window.setTimeout(() => app.classList.add("idle"), 2200);
}
window.addEventListener("pointermove", (e) => (e.movementX || e.movementY) && wake());
window.addEventListener("pointerdown", (e) => {
  fingers(e.pointerType === "touch");
  wake();
  if (session?.running) session.unblock();
}, true);

function fingers(on: boolean) {
  if (app.classList.contains("fingers") === on) return;
  app.classList.toggle("fingers", on);
  layout();
}
if (matchMedia("(hover: none) and (pointer: coarse)").matches) app.classList.add("fingers");

// ---- window buttons

const soundButton = btn("Sound", Volume2, toggleSound);
const fullButton = btn("Full screen (Alt+Enter)", Maximize, () => void toggleFull());
const railButtons = [
  btn("Pause (Alt+P)", Pause, () => pause()),
  soundButton,
  btn("Controls", Gamepad2, openHelp),
  btn("Settings", Settings, openSettings),
  fullButton,
];
railButtons.slice(1, 4).forEach((b) => b.classList.add("desk"));
for (const b of railButtons) b.firstElementChild!.setAttribute("width", "21");
rail.append(...railButtons);
fullButton.hidden = !document.fullscreenEnabled;

function toggleSound() {
  prefs.muted = !prefs.muted;
  savePrefs();
  if (state === "playing") {
    screen.focus();
    say(1500, prefs.muted ? "Sound off" : "Sound on");
  }
}

async function toggleFull() {
  if (document.fullscreenElement) return document.exitFullscreen();
  try {
    await app.requestFullscreen({ navigationUI: "hide" });
  } catch {
    return;
  }
  const { keyboard } = navigator as Navigator & { keyboard?: { lock?(codes: string[]): Promise<void> } };
  // With this, Escape stays a key of the game; only Chrome has it, and only on https and localhost.
  const kept = await keyboard?.lock?.(["Escape"]).then(() => true, () => false);
  const orientation = window.screen.orientation as ScreenOrientation & { lock?(to: string): Promise<void> };
  if (app.classList.contains("fingers")) await orientation?.lock?.("landscape").catch(() => {});
  else if (!kept && state === "playing") say(6000, tip("leaves full screen first, press it again to go back in the game", "Esc"));
  if (state === "playing") screen.focus();
}
document.addEventListener("fullscreenchange", () => {
  const full = !!document.fullscreenElement;
  fullButton.replaceChildren(icon(full ? Minimize : Maximize, 21));
  label(fullButton, (full ? "Leave full screen" : "Full screen") + " (Alt+Enter)");
  layout();
});
screen.addEventListener("dblclick", () => session?.screen !== SCREEN.kit && !app.classList.contains("fingers") && void toggleFull());

window.addEventListener("keydown", (e) => {
  if (state === "playing") app.classList.add("idle");
  if (session?.running && !e.repeat) session.unblock();
  const command = e.altKey && !e.metaKey && !e.repeat && { Enter: toggleFull, KeyM: toggleSound, KeyP: togglePause }[e.code];
  if (command) {
    e.preventDefault();
    e.stopImmediatePropagation();
    void command();
  } else if (state === "playing" && session?.screen === SCREEN.intro && ["Enter", "Space", "Escape"].includes(e.code)) {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (!e.repeat) skipIntro();
  } else if (state === "playing" && shown === SCREEN.test && e.code === "Enter" && !e.repeat) {
    session?.tap("KeyQ");
  } else if (state === "playing" && shown === SCREEN.menu && hint.textContent) {
    say(); // Whoever presses keys has found them.
  } else if (state === "paused" && e.code === "Escape" && !$("dialog[open]")) {
    // The page's own pause: Escape goes on, and must not reach the game.
    e.preventDefault();
    resume();
  }
}, true);

function togglePause() {
  if (state === "playing") pause();
  else if (state === "paused" && !$("dialog[open]")) resume();
}

// ---- touch buttons

const TOUCH: Record<string, IconNode> = {
  ArrowUp: ArrowBigUp, ArrowDown: ArrowBigDown, ArrowLeft: ArrowBigLeft, ArrowRight: ArrowBigRight,
};
function touchKey(code: string, name: string, text = "", area = "") {
  const b = el("button", "", text);
  b.dataset.key = code;
  b.setAttribute("aria-label", name);
  b.tabIndex = -1;
  if (!text) b.append(icon(TOUCH[code] ?? Keyboard, 30));
  if (area) b.style.gridArea = area;
  return b;
}
function touchButtons(screenNow: number) {
  releaseTouch();
  if (screenNow === SCREEN.intro) return touch.replaceChildren();
  if (screenNow === SCREEN.race || screenNow === SCREEN.paused) {
    touch.replaceChildren(
      box("left steer", touchKey("ArrowLeft", "Steer left"), touchKey("ArrowRight", "Steer right")),
      box("right pedals", touchKey("ArrowUp", "Accelerate", "GO"), touchKey("ArrowDown", "Brake", "Brake")),
    );
    return;
  }
  const type = touchKey("", "Type a name", "", "b");
  touch.replaceChildren(
    box(
      "left pad",
      touchKey("ArrowUp", "Up", "", "u"), touchKey("ArrowLeft", "Left", "", "l"),
      touchKey("ArrowDown", "Down", "", "d"), touchKey("ArrowRight", "Right", "", "r"),
    ),
    box("right", type, touchKey("Escape", "Back", "Back"), touchKey("Enter", "OK", "OK")),
  );
  type.onclick = () => typing.focus();
}

/** Which finger is on which button. A thumb can slide from one to the other. */
const pressing = new Map<number, HTMLElement>();
function setTouch() {
  if (!session) return;
  session.controls.touch = new Set([...pressing.values()].map((b) => b.dataset.key!));
  for (const b of touch.querySelectorAll("button")) b.classList.toggle("down", [...pressing.values()].includes(b));
}
function releaseTouch() {
  pressing.clear();
  setTouch();
}
function finger(e: PointerEvent) {
  const b = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("#touch button");
  if (b?.dataset.key) pressing.set(e.pointerId, b);
  setTouch();
}
touch.addEventListener("pointerdown", (e) => {
  // The first button gets all events of its finger, also outside of it.
  finger(e);
  if (pressing.has(e.pointerId)) e.preventDefault();
});
touch.addEventListener("pointermove", (e) => pressing.has(e.pointerId) && finger(e));
for (const over of ["pointerup", "pointercancel"] as const)
  window.addEventListener(over, (e) => pressing.delete(e.pointerId) && setTouch());
touch.addEventListener("contextmenu", (e) => e.preventDefault());

// The keyboard of a phone sends text, not keys.
typing.addEventListener("beforeinput", (e) => {
  e.preventDefault();
  if (!session?.running) return;
  if (e.inputType === "deleteContentBackward") session.tap("Backspace");
  else if (e.inputType === "insertLineBreak") session.tap("Enter");
  else for (const c of e.data ?? "") session.tap("typed " + c, c);
});

// ---- gamepads

const padNames = () => gamepads().map((p) => p.id.replace(/\s*\(.*$/, "") || "Gamepad");
window.addEventListener("gamepadconnected", () => {
  if (state === "playing") say(3000, `Connected: ${padNames().join(", ")}`);
});
window.addEventListener("gamepaddisconnected", () => state === "playing" && pause("Gamepad disconnected"));

/** A and Start press the main button of the start and pause screens. */
let padWasDown = false;
setInterval(() => {
  const down = gamepads().some((p) => p.buttons[0]?.pressed || p.buttons[9]?.pressed);
  if (down && !padWasDown && state !== "playing" && state !== "loading" && !$("dialog[open]"))
    card.querySelector<HTMLElement>(".primary")?.click();
  if (down && !padWasDown && state === "playing") skipIntro();
  padWasDown = down;
  // A gamepad button does not count as a permission for sound.
  if (state === "playing" && session?.silent && !hint.textContent && !document.hidden)
    say(4000, icon(VolumeX), "Click or press a key once for sound.");
}, 60);

// ---- dialogs

let resumeAfter = false;
function open(dialog: HTMLDialogElement, title: string, ...content: Child[]) {
  resumeAfter ||= state === "playing";
  if (state === "playing") session?.pause();
  if (document.pointerLockElement) document.exitPointerLock();
  const heading = el("h2", "", title);
  heading.id = dialog.id + "-title";
  const head = el("header");
  head.append(heading, btn("Close", X, () => dialog.close()));
  dialog.replaceChildren(head, box("body", ...content));
  if (!dialog.open) dialog.showModal();
}
function closeDialogs() {
  resumeAfter = false;
  for (const d of [helpDialog, settingsDialog]) if (d.open) d.close();
}
for (const dialog of [helpDialog, settingsDialog]) {
  dialog.addEventListener("close", () => {
    if (resumeAfter && state === "playing") resume();
    resumeAfter = false;
  });
  dialog.addEventListener("click", (e) => e.target === dialog && dialog.close());
}

function table(...rows: [string, ...Child[]][]) {
  const list = el("dl");
  for (const [what, ...how] of rows) {
    const value = el("dd");
    value.append(...how);
    list.append(el("dt", "", what), value);
  }
  return list;
}
const pads = () => {
  const names = padNames();
  return el("p", "", names.length ? `Connected: ${names.join(", ")}` : "Connect one and press a button on it. The menus work with it too.");
};
function openHelp() {
  const sets: [string, string[], string[], string[]][] = [
    ["Left hand", ["Shift"], ["Ctrl"], ["Z", "X"]],
    ["Left hand, other set", ["F"], ["C"], ["Z", "X"]],
    ["Right hand", ["O"], ["L"], ["[", "]"]],
    ["Right hand, other set", ["Right Shift"], ["Right Ctrl"], [";", "'"]],
    ["One player", ["Q"], ["A"], ["O", "P"]],
  ];
  open(
    helpDialog,
    "Controls",
    el("h3", "", "Racing alone"),
    table(
      ["Steer", ...keys("←", "→"), "or", ...keys("O", "P")],
      ["Accelerate", ...keys("↑"), "or", ...keys("Z"), "or", ...keys("Q")],
      ["Brake", ...keys("↓"), "or", ...keys("X"), "or", ...keys("A")],
      ["Pause", ...keys("Esc"), "again to leave the race,", ...keys("F1"), "to go on"],
    ),
    el("h3", "", "Menus"),
    table(["Choose", ...keys("↑", "↓", "←", "→")], ["OK", ...keys("Enter")], ["Back", ...keys("Esc")]),
    el("h3", "", "Two to four players"),
    el("p", "", "The game asks who uses what before the first race. Joystick 1 is the first gamepad or the arrow keys, joystick 2 is the second gamepad. The names below are the keys of an English keyboard; on others, use the keys in the same places."),
    table(...sets.map(([who, go, brake, steer]): [string, ...Child[]] => [who, ...keys(...go), "go", ...keys(...brake), "brake", ...keys(...steer), "steer"])),
    el("h3", "", "Gamepad"),
    pads(),
    table(
      ["Steer, choose", "Left stick or D-pad"],
      ["Accelerate, OK", ...keys("A"), "or right trigger"],
      ["Brake, back", ...keys("B"), "or left trigger"],
      ["Pause, go on", ...keys("Start")],
      ["Leave a paused race", ...keys("Back")],
    ),
    el("h3", "", "Construction kit"),
    el("p", "", "Click the picture to use the mouse in it. Esc lets go of the mouse and goes back."),
    el("h3", "", "This page"),
    table(
      ["Full screen", ...keys("Alt", "Enter"), "or double-click"],
      ["Sound on, off", ...keys("Alt", "M")],
      ["Pause anywhere", ...keys("Alt", "P")],
    ),
  );
}

function setting(name: string, control: Child, note = "") {
  const text = el("div");
  text.append(el("strong", "", name));
  if (note) text.append(el("p", "", note));
  return box("setting", text, control);
}
function openSettings() {
  const volume = el("input");
  Object.assign(volume, { type: "range", min: "0", max: "100", value: String(prefs.muted ? 0 : Math.round(prefs.volume * 100)) });
  volume.setAttribute("aria-label", "Volume");
  const amount = el("output", "", volume.value);
  volume.oninput = () => {
    amount.textContent = volume.value;
    if (+volume.value) prefs.volume = +volume.value / 100;
    prefs.muted = !+volume.value;
    savePrefs();
  };
  const picture = box("choice");
  picture.setAttribute("role", "radiogroup");
  picture.setAttribute("aria-label", "Picture");
  for (const [value, text] of [["sharp", "Sharp"], ["soft", "Soft"], ["tv", "Old monitor"]]) {
    const input = el("input");
    Object.assign(input, { type: "radio", name: "picture", value, checked: prefs.picture === value });
    input.onchange = () => ((prefs.picture = value), savePrefs());
    const option = el("label");
    option.append(input, el("span", "", text));
    picture.append(option);
  }
  const light = el("input");
  Object.assign(light, { type: "checkbox", checked: prefs.glow });
  light.setAttribute("aria-label", "Glow around the picture");
  light.onchange = () => {
    prefs.glow = light.checked;
    savePrefs();
    drawGlow();
  };
  const bytes = [...(game?.files.values() ?? [])].reduce((n, b) => n + b.length, 0);
  const files = box("row");
  files.style.paddingTop = "0";
  files.append(
    button("Choose others", FolderOpen, () => (closeDialogs(), session?.pause(), setup())),
    ...(game && !game.cd ? [button("Add CD image", Disc3, () => filesInput.click())] : []),
  );
  if (game?.from === "browser")
    files.append(
      button("Forget them", X, async () => {
        await library.forget();
        location.reload();
      }),
    );
  const actions = box("row");
  if (session) {
    const restart = button("Restart the game", RotateCcw, () => {
      if (restart.dataset.sure) return closeDialogs(), play();
      restart.dataset.sure = "1";
      restart.lastChild!.textContent = "Really? A running race is lost";
    });
    actions.append(restart);
  }
  open(
    settingsDialog,
    "Settings",
    setting("Volume", box("", volume, amount), game?.cd ? "The CD music is off at first. Turn it on in the game: Extra options, CD music." : ""),
    setting("Picture", picture),
    setting("Glow around the picture", light),
    setting(
      "Game files",
      files,
      `${game?.from === "server" ? "From this server" : "Kept in this browser"}, ${(bytes / 1e6).toFixed(0)} MB, ${game?.cd ? "with CD music" : "without CD music"}`,
    ),
    actions,
  );
}

savePrefs();
boot().catch(failed);
