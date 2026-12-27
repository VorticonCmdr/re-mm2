import {
  ArrowLeft,
  ArrowRight,
  ChevronLeft,
  ChevronRight,
  Download,
  Grid2x2,
  Minus,
  Plus,
  Scan,
  Play,
  Pause,
  X,
  Maximize2,
  Minimize2,
  Blend,
  Film,
  Pencil,
} from "lucide";
import { type Asset, info, fileName, stem, related } from "./catalog";
import { type Library, word, dword, ascii } from "./files";
import { picture, directions, inspect, film, crop, vehicleFrames, type Layer } from "./render";
import { player } from "./audio";
import { $, el, btn, icon, options, download, hex } from "./ui";

function records(b: Uint8Array, save: boolean) {
  let lines: string[] = [];
  if (save) {
    lines.push(
      "Level  " + word(b, 8),
      "Screen  " + word(b, 0x408) + " × " + word(b, 0x40a),
      "",
      "DRIVERS       POINTS    GAMES",
    );
    for (let i = 0; i < 16; i++)
      lines.push(
        ascii(b, 0xca + i * 6, 6).padEnd(14) +
          String(word(b, 18 + i * 12)).padEnd(10) +
          word(b, 20 + i * 12),
      );
  }
  lines.push("", "COURSE    3 LAPS             1 LAP");
  function time(p: number) {
    const n = dword(b, p + 2),
      t = word(b, p) & 16383;
    const name = Array.from(
      { length: 6 },
      (_, i) => " ABCDEFGHIJKLMNOPQRSTUVWXYZ-"[(n >>> (27 - i * 5)) & 31] ?? "?",
    ).join("");
    return name + " " + (t / 50).toFixed(2) + "s";
  }
  for (let i = 0; i < (save ? 27 : 999); i++) {
    const p = (save ? 0x25a : 0) + 12 * i;
    lines.push(String(i).padEnd(10) + time(p).padEnd(19) + time(p + 6));
  }
  return lines.join("\n");
}
function dataView(a: Asset, b: Uint8Array, stage: HTMLElement, tools: HTMLElement) {
  const pre = el("pre"),
    modes = ["Hex"];
  if (a.group === "Text" || a.path.endsWith("EMPTY.ZLO")) modes.unshift("Text");
  if (/(NVRFILE|CONRECS)\.DAT/.test(a.path)) modes.unshift("Records");
  if (a.group === "Audio banks" || a.group === "Archives") modes.unshift("Contents");
  function draw(mode: string) {
    const lines: string[] = [];
    if (mode === "Text") pre.textContent = new TextDecoder("windows-1252").decode(b);
    else if (mode === "Records") pre.textContent = records(b, a.path.endsWith("NVRFILE.DAT"));
    else if (mode === "Contents") {
      const archive = a.group === "Archives";
      for (let p = archive ? 56 : 0; p + 40 <= b.length; ) {
        const name = archive ? ascii(b, p, 16) : ascii(b, p, 4) + "  " + ascii(b, p + 8, 32);
        const length = archive ? 48 + dword(b, p + 20) : dword(b, p + 4);
        lines.push(name.padEnd(36) + length + " B");
        if (!length) break;
        p += length;
      }
      pre.textContent = lines.join("\n");
    } else {
      for (let p = 0; p < Math.min(b.length, 65536); p += 16) {
        const bytes = Array.from(b.subarray(p, p + 16));
        lines.push(
          p.toString(16).padStart(6, "0") +
            "   " +
            bytes.map(hex).join(" ").padEnd(49) +
            bytes.map((c) => (c >= 32 && c <= 126 ? String.fromCharCode(c) : ".")).join(""),
        );
      }
      pre.textContent = lines.join("\n") + (b.length > 65536 ? "\nShowing first 64 KiB" : "");
    }
    pre.scrollTop = 0;
  }
  if (modes.length > 1) tools.append(options(modes, "Data view", draw));
  draw(modes[0]);
  stage.replaceChildren(pre);
}

function palette(b: Uint8Array, panel: HTMLElement) {
  const swatches = el("div", "palette"),
    status = el("small", "", "Hover for color · click to copy");
  for (let i = 0; i < 256; i++) {
    const code = "#" + Array.from(b.subarray(i * 3, i * 3 + 3), hex).join("");
    const cell = el("span");
    cell.style.background = code;
    cell.title = i + "  " + code;
    cell.onmouseenter = () => (status.textContent = "Index " + i + " · " + code);
    cell.onclick = async () => {
      try {
        await navigator.clipboard.writeText(code);
        status.textContent = "Copied " + code;
      } catch {
        status.textContent = code;
      }
    };
    swatches.append(cell);
  }
  panel.append(el("h3", "", "Palette"), swatches, status);
}

async function visual(
  a: Asset,
  lib: Library,
  stage: HTMLElement,
  tools: HTMLElement,
  save: HTMLElement,
  panel: HTMLElement,
  signal: AbortSignal,
) {
  const b = lib.get(a.path)!,
    video = a.kind === "Videos",
    sprite = a.kind === "Sprites" && a.group === "Vehicles";
  const face = /\/FACES\d+\.PCX$/.test(a.path);
  let layer: Layer = "Artwork",
    transparent = sprite;
  const reel = video ? film(a, b) : [];
  let src = video ? reel[0] : await picture(a, lib, layer, false, transparent);
  if (signal.aborted) return;
  let frames = reel,
    frame = 0,
    timer = 0,
    grid = false,
    zoom = 1,
    x = 0,
    y = 0;
  const view = el("div", "viewport"),
    pixels = el("div", "pixels"),
    readout = el("output"),
    z = el("button", "zoom", "Fit");
  const controls = el("div", "row controls");
  stage.replaceChildren(view, readout);
  view.append(pixels);
  const png = btn(
    "Download PNG",
    Download,
    () =>
      src.toBlob((blob) => {
        if (blob) download(stem(a.path) + (frames.length ? "-" + (frame + 1) : "") + ".png", blob);
      }),
    "Download PNG",
  );
  png.className = "primary";
  save.prepend(png);
  if (a.path.endsWith(".PCX")) palette(b.subarray(-768), panel);
  const dimensions = el("span", "dimensions");
  panel.querySelector("dl")!.prepend(el("dt", "", "Dimensions"), dimensions);
  let fit = true;
  function paint() {
    const w = src.width,
      h = src.height;
    if (fit) zoom = Math.min((view.clientWidth - 32) / w, (view.clientHeight - 32) / h, 16);
    zoom = Math.max(0.02, zoom);
    dimensions.textContent = w + " × " + h + " px";
    x = Math.max((-w * zoom) / 2, Math.min((w * zoom) / 2, x));
    y = Math.max((-h * zoom) / 2, Math.min((h * zoom) / 2, y));
    pixels.style.width = w * zoom + "px";
    pixels.style.height = h * zoom + "px";
    pixels.style.transform = "translate(calc(-50% + " + x + "px),calc(-50% + " + y + "px))";
    pixels.style.setProperty(
      "--step",
      zoom *
        (a.track
          ? /MINI/.test(a.track.sheet)
            ? 16
            : 32
          : a.kind === "Courses" && layer === "Artwork"
            ? 96
            : a.group === "Tilesets"
              ? 32
              : zoom >= 5
                ? 1
                : 8) +
        "px",
    );
    pixels.classList.toggle("lined", grid);
    pixels.replaceChildren(src);
    z.textContent = Math.round(zoom * 100) + "%";
  }
  function reset() {
    x = y = 0;
    fit = true;
    paint();
  }
  function scale(next: number, dx = 0, dy = 0) {
    next = Math.min(64, Math.max(0.02, next));
    x = dx + ((x - dx) * next) / zoom;
    y = dy + ((y - dy) * next) / zoom;
    zoom = next;
    fit = false;
    paint();
  }
  z.title = "Actual size";
  z.onclick = () => scale(1);
  const lines = btn("Toggle grid", Grid2x2, () => {
    grid = !grid;
    lines.setAttribute("aria-pressed", String(grid));
    paint();
  });
  controls.append(
    btn("Zoom out", Minus, () => scale(zoom / 1.5)),
    z,
    btn("Zoom in", Plus, () => scale(zoom * 1.5)),
    btn("Fit to view", Scan, reset),
    lines,
  );
  tools.append(controls);
  const resize = new ResizeObserver(paint);
  resize.observe(view);
  view.onwheel = (e) => {
    e.preventDefault();
    const r = view.getBoundingClientRect();
    scale(
      zoom * Math.exp(-e.deltaY * 0.002),
      e.clientX - r.left - r.width / 2,
      e.clientY - r.top - r.height / 2,
    );
  };
  view.ondblclick = () => (fit ? scale(1) : reset());
  let drag: { x: number; y: number } | undefined;
  view.onpointerdown = (e) => {
    drag = { x: e.clientX - x, y: e.clientY - y };
    view.setPointerCapture(e.pointerId);
  };
  view.onlostpointercapture = () => (drag = undefined);
  view.onpointermove = (e) => {
    if (drag) {
      x = e.clientX - drag.x;
      y = e.clientY - drag.y;
      paint();
      return;
    }
    const r = src.getBoundingClientRect(),
      px = Math.floor((e.clientX - r.left) / zoom),
      py = Math.floor((e.clientY - r.top) / zoom);
    if (px < 0 || py < 0 || px >= src.width || py >= src.height) {
      readout.textContent = "";
      return;
    }
    const color = Array.from(
      src.getContext("2d")!.getImageData(px, py, 1, 1).data.slice(0, 3),
      hex,
    ).join("");
    readout.textContent = [px + ", " + py, "#" + color, inspect(a, b, px, py, lib)]
      .filter(Boolean)
      .join("  ·  ");
  };
  view.onpointerleave = () => (readout.textContent = "");
  const timeline = el("div", "row timeline"),
    play = btn("Play frames", Play, toggle),
    range = el("input"),
    index = el("span");
  range.type = "range";
  range.min = "0";
  range.setAttribute("aria-label", "Frame");
  range.oninput = () => {
    stop();
    seek(+range.value);
  };
  function seek(i: number) {
    frame = (i + frames.length) % frames.length;
    src = frames[frame];
    range.value = String(frame);
    index.textContent = frame + 1 + " / " + frames.length;
    paint();
  }
  function stop() {
    clearInterval(timer);
    timer = 0;
    play.replaceChildren(icon(Play));
    play.title = "Play frames";
    play.setAttribute("aria-label", play.title);
  }
  function toggle() {
    if (timer) {
      stop();
      return;
    }
    play.replaceChildren(icon(Pause));
    play.title = "Pause frames";
    play.setAttribute("aria-label", play.title);
    timer = window.setInterval(
      () => seek(frame + 1),
      video ? ((a.path.endsWith("CM.ZLO") ? 3 : 6) * 1000) / 70 : 130,
    );
  }
  function animate() {
    timeline.replaceChildren(
      play,
      btn("Previous frame", ChevronLeft, () => {
        stop();
        seek(frame - 1);
      }),
      range,
      btn("Next frame", ChevronRight, () => {
        stop();
        seek(frame + 1);
      }),
      index,
    );
    range.max = String(frames.length - 1);
    tools.before(timeline);
    seek(0);
    reset();
  }
  if (video) animate();
  async function redraw() {
    stop();
    timeline.remove();
    frames = [];
    let next;
    try {
      next = await picture(a, lib, layer, false, transparent);
    } catch (e) {
      readout.textContent = String(e);
      return;
    }
    if (signal.aborted) return;
    if (layer === "Vehicle") {
      frames = Array.from({ length: 15 }, (_, i) => crop(next, 0, i * 24, 24, 24));
      animate();
    } else {
      src = next;
      if (a.track || a.path.endsWith(".PCX")) paint();
      else reset();
    }
  }
  if (a.track || a.kind === "Courses") {
    const layers: Layer[] = ["Artwork"];
    if (a.track) {
      if (lib.has(a.track.collision)) layers.push("Surfaces");
      if (directions(a, lib)) layers.push("Directions");
    } else {
      layers.push("Blocks", "Vehicle");
      if (word(b, 0x244c)) layers.push("Portrait");
    }
    tools.prepend(
      options(layers, "View layer", (v) => {
        layer = v as Layer;
        void redraw();
      }),
    );
    const note = el("p", "muted");
    if (a.track)
      note.textContent =
        "Hover to inspect tiles." +
        (directions(a, lib)
          ? " Direction arrows show steering in cyan and reduced speed in yellow."
          : "");
    else
      note.textContent = "Explore the course, block sheet and vehicle frames using the layer menu.";
    panel.append(note);
  }
  if (sprite || face) {
    const flip = btn(
      "Browse frames",
      Film,
      () => {
        if (frames.length) {
          flip.setAttribute("aria-pressed", "false");
          fit = true;
          x = y = 0;
          void redraw();
          return;
        }
        const sheet = src;
        frames = face
          ? Array.from({ length: 4 }, (_, i) => crop(sheet, i * 48, 0, 48, 48))
          : vehicleFrames(a, sheet);
        flip.setAttribute("aria-pressed", "true");
        animate();
      },
      "Frames",
    );

    tools.prepend(flip);
    if (sprite) {
      flip.click();
      panel.append(
        el(
          "p",
          "muted",
          "32 directions from nine mirrored poses. Toggle Frames for the full sheet.",
        ),
      );
    }
  }
  if (a.path.endsWith(".PCX")) {
    const key = btn("Toggle transparency for palette index 0", Blend, () => {
      transparent = !transparent;
      key.setAttribute("aria-pressed", String(transparent));
      if (frames.length) {
        fit = true;
        x = y = 0;
      }
      tools.querySelector('[aria-label="Browse frames"]')?.setAttribute("aria-pressed", "false");
      void redraw();
    });
    key.setAttribute("aria-pressed", String(transparent));
    controls.append(key);
  }
  reset();
  signal.addEventListener("abort", () => {
    resize.disconnect();
    stop();
  });
}

// Only hand the selected original files to the new same-origin editor window.
function editTrack(a: Asset, lib: Library) {
  const child = window.open("./editor.html?viewer=1&path=" + encodeURIComponent(a.path), "_blank");
  if (!child) return;
  const paths = a.track
    ? [
        a.path,
        a.track.sheet,
        a.track.collision,
        a.track.directions || "MAPS/1PLMAPS/" + stem(a.path),
      ]
    : [a.path, "PRESENT/CONBLOCK.PCX", "PRESENT/SURFACE.PCX", "PRESENT/PARALLAX.PCX"];
  const ready = (event: MessageEvent) => {
    if (event.source !== child || event.origin !== location.origin || event.data !== "mm2-ready")
      return;
    window.removeEventListener("message", ready);
    child.postMessage(
      {
        type: "mm2-files",
        files: paths.filter((path) => lib.has(path)).map((path) => [path, lib.get(path)]),
      },
      location.origin,
    );
  };
  window.addEventListener("message", ready);
  setTimeout(() => window.removeEventListener("message", ready), 30000);
}

export function preview(
  lib: Library,
  assets: Asset[],
  items: Asset[],
  start: Asset,
  favorite: (a: Asset) => HTMLButtonElement,
  closed: () => void,
  opened: (a: Asset) => void,
) {
  const dialog = $<HTMLDialogElement>("#detail");
  let current = items.indexOf(start),
    controller = new AbortController();
  const stack: { items: Asset[]; current: number }[] = [];
  const go = (n: number) => {
    current = (current + n + items.length) % items.length;
    void show();
  };
  async function show() {
    controller.abort();
    controller = new AbortController();
    const { signal } = controller;
    const a = items[current];
    let b: Uint8Array;
    try {
      b = lib.get(a.path)!;
    } catch {
      b = new Uint8Array();
    }
    opened(a);
    const top = el("div", "row detailTop"),
      body = el("div", "body"),
      left = el("div", "left"),
      stage = el("div", "stage"),
      tools = el("div", "row tools");
    const panel = el("section", "panel"),
      save = el("div", "save"),
      dl = el("dl");
    const full = btn(
      "Toggle expanded view",
      dialog.classList.contains("full") ? Minimize2 : Maximize2,
      () => {
        dialog.classList.toggle("full");
        full.replaceChildren(icon(dialog.classList.contains("full") ? Minimize2 : Maximize2));
      },
    );
    const close = btn("Close preview", X, () => dialog.close());
    top.append(
      btn("Previous asset", ArrowLeft, () => go(-1)),
      el("span", "counter", current + 1 + " / " + items.length),
      btn("Next asset", ArrowRight, () => go(1)),
      el("h2", "", a.name),
      favorite(a),
      full,
      close,
    );
    if (stack.length)
      top.prepend(
        btn(
          "Back to previous selection",
          ChevronLeft,
          () => {
            ({ items, current } = stack.pop()!);
            void show();
          },
          "Back",
        ),
      );
    for (const [k, v] of Object.entries(info(a, b)))
      dl.append(el("dt", "", k), el("dd", "", String(v)));
    panel.append(el("h3", "", a.kind), el("h2", "", a.name), el("code", "", a.path), dl, save);
    if (b)
      save.append(
        btn(
          "Download source file",
          Download,
          () => download(fileName(a), new Blob([b.slice()])),
          "Original file",
        ),
      );
    if (a.track || a.kind === "Courses")
      save.prepend(btn("Edit track", Pencil, () => editTrack(a, lib), "Edit track"));
    stage.textContent = "Decoding…";
    left.append(stage, tools);
    body.append(left, panel);
    dialog.replaceChildren(top, body);
    if (!dialog.open) dialog.showModal();
    close.focus({ preventScroll: true });
    try {
      if (["Sound effects", "Music"].includes(a.kind))
        await player(a, b, stage, tools, save, signal);
      else if (a.kind === "Data files" && !["Directions", "Surfaces"].includes(a.group))
        dataView(a, b, stage, tools);
      else await visual(a, lib, stage, tools, save, panel, signal);
      if (signal.aborted) return;
      const links = related(a, assets, b);
      if (links.length) {
        panel.append(el("h3", "related", a.chunk ? "Instruments" : "Related assets"));
        links.forEach((other, i) => {
          const link = btn(
            "Inspect " + other.path,
            ChevronRight,
            () => {
              stack.push({ items, current });
              items = links;
              current = i;
              void show();
            },
            other.group === "Vehicles"
              ? other.kind + " · " + other.name
              : other.kind === "Data files"
                ? fileName(other)
                : other.name,
          );
          link.className = "link";
          panel.append(link);
        });
      }
    } catch (error) {
      stage.textContent = "Preview unavailable. " + String(error);
    }
  }
  dialog.onkeydown = (e) => {
    if ((e.target as HTMLElement).matches("input,select,audio")) return;
    if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
      e.preventDefault();
      go(e.key === "ArrowRight" ? 1 : -1);
    }
    if (e.code === "Space") {
      const audio = dialog.querySelector("audio");
      const ctrl = dialog.querySelector<HTMLButtonElement>(".timeline button");
      if (audio || ctrl) {
        e.preventDefault();
        if (audio) audio.paused ? void audio.play() : audio.pause();
        else ctrl?.click();
      }
    }
  };
  dialog.onclick = (e) => {
    if (e.target === dialog) dialog.close();
  };
  dialog.onclose = () => {
    controller.abort();
    dialog.replaceChildren();
    dialog.classList.remove("full");
    closed();
  };
  void show();
}
