import { viewer_pcx, viewer_course, viewer_film } from "../../wasm/mm2_web";
import { word, type Library } from "./files";
import { stem, type Asset } from "./catalog";

export function canvas(w: number, h: number) {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  c.getContext("2d")!.imageSmoothingEnabled = false;
  return c;
}
export function crop(src: HTMLCanvasElement, x: number, y: number, w: number, h: number) {
  const c = canvas(w, h);
  c.getContext("2d")!.drawImage(src, -x, -y);
  return c;
}
function indexed(w: number, h: number, px: Uint8Array, pal: Uint8Array, key = -1) {
  const c = canvas(w, h),
    ctx = c.getContext("2d")!,
    im = ctx.createImageData(w, h);
  for (let i = 0; i < px.length; i++) {
    const j = px[i] * 3;
    im.data[i * 4] = pal[j];
    im.data[i * 4 + 1] = pal[j + 1];
    im.data[i * 4 + 2] = pal[j + 2];
    im.data[i * 4 + 3] = px[i] === key ? 0 : 255;
  }
  ctx.putImageData(im, 0, 0);
  return c;
}
const sheets = new WeakMap<Uint8Array, HTMLCanvasElement>();
export function pcx(b: Uint8Array, key = -1) {
  if (!b) throw Error("The matching PCX file is missing. Open the complete game folder.");
  if (key < 0 && sheets.has(b)) return sheets.get(b)!;
  const c = indexed(
    word(b, 8) - word(b, 4) + 1,
    word(b, 10) - word(b, 6) + 1,
    viewer_pcx(b),
    b.subarray(-768),
    key,
  );
  if (key < 0) sheets.set(b, c);
  return c;
}
export function logo(b: Uint8Array) {
  const c = crop(pcx(b), 60, 2, 204, 82),
    ctx = c.getContext("2d")!,
    im = ctx.getImageData(0, 0, c.width, c.height);
  for (let i = 0; i < im.data.length; i += 4)
    if (im.data[i] + im.data[i + 1] + im.data[i + 2] === 0) im.data[i + 3] = 0;
  ctx.putImageData(im, 0, 0);
  return c;
}
function field(b: Uint8Array, cols: number, rows: number) {
  if (!cols || !rows || cols * rows > 30000 || b.length !== 4 + 4 * cols * rows)
    throw Error("Invalid WRD map");
}
function surfaceColor(value: number) {
  return value === 0
    ? "#202533"
    : value === 1
      ? "#6c819b"
      : "hsl(" + ((value * 137) % 360) + " 74% 60%)";
}
function collision(
  ctx: CanvasRenderingContext2D,
  b: Uint8Array,
  t: number,
  x: number,
  y: number,
  unit: number,
) {
  for (let i = 0; i < 16; i++) {
    ctx.fillStyle = surfaceColor(b[t * 16 + i]);
    ctx.fillRect(x + (i % 4) * unit, y + (i >> 2) * unit, unit, unit);
  }
}
function arrows(c: HTMLCanvasElement, b: Uint8Array, scale: number) {
  const ctx = c.getContext("2d")!,
    w = b[1],
    h = b[3];
  if (!w || !h || b.length !== 4 + w * h * 2) throw Error("Invalid direction map");
  for (let i = 0; i < w * h; i++) {
    const v = b[4 + w * h + i];
    if (!v) continue;
    ctx.save();
    ctx.translate((Math.floor(i / h) + 0.5) * scale, ((i % h) + 0.5) * scale);
    ctx.scale(scale / 32, scale / 32);
    ctx.rotate(((v - 1) * Math.PI) / 16);
    ctx.fillStyle = v > 64 ? "#ff4660" : v > 32 ? "#ffbf2e" : "#64fff6";
    ctx.strokeStyle = "#10101b";
    ctx.lineWidth = 2;
    const path = new Path2D("M0 -13L11 0H4V12H-4V0H-11Z");
    ctx.stroke(path);
    ctx.fill(path);
    ctx.restore();
  }
}
export function directions(a: Asset, lib: Library) {
  return lib.get(a.track?.directions || "MAPS/1PLMAPS/" + stem(a.path));
}
export type Layer = "Artwork" | "Surfaces" | "Directions" | "Blocks" | "Vehicle" | "Portrait";
function map(a: Asset, lib: Library, layer: Layer, thumb: boolean) {
  const b = lib.get(a.path)!,
    t = a.track!,
    w = b[1],
    h = b[3];
  field(b, w, h);
  const mini = /MINI/.test(t.sheet),
    unit = mini ? 16 : 32;
  const size = thumb ? Math.min(unit, 8) : unit;
  const c = canvas(w * size, h * size),
    ctx = c.getContext("2d")!;
  const col = lib.get(t.collision);
  const src = layer === "Surfaces" ? null : pcx(lib.get(t.sheet)!, 0);
  if (!src && !col) throw Error("The COLLIS data is missing.");
  if (src) {
    ctx.fillStyle = ctx.createPattern(crop(src, 192, 800, 32, 32), "repeat")!;
    ctx.fillRect(0, 0, c.width, c.height);
  }
  for (let i = 0; i < w * h; i++) {
    const x = Math.floor(i / h) * size,
      y = (i % h) * size;
    const id = word(b, 4 + i * 2);
    if (src)
      ctx.drawImage(src, (id % 10) * 32, Math.floor(id / 10) * 32, unit, unit, x, y, size, size);
    else collision(ctx, col!, b[4 + w * h * 2 + i * 2], x, y, size / 4);
  }
  if (layer === "Directions") arrows(c, directions(a, lib)!, size);
  return c;
}
function course(b: Uint8Array, lib: Library, layer: Layer, thumb: boolean) {
  const main = lib.get("PRESENT/CONBLOCK.PCX");
  if (!main) throw Error("Open the MM2 folder with PRESENT/CONBLOCK.PCX for the course palette.");
  const pal = main.subarray(-768);
  if (layer === "Vehicle") return indexed(24, 360, b.subarray(0x28c, 0x244c), pal, 0);
  if (layer === "Portrait") return indexed(48, 62, b.subarray(0x244c, 0x2fec), pal);
  const px = viewer_course(b);
  if (layer === "Blocks") return indexed(320, 1056, px, pal);
  // 3 columns of 96px squares beginning after the 32px texture strip.
  const tiles = courseTiles(b, lib, px);
  const unit = thumb ? 16 : 96,
    c = canvas(unit * 25, unit * 25),
    ctx = c.getContext("2d")!;
  for (let i = 0; i < 625; i++) {
    const id = b[27 + i];
    ctx.drawImage(tiles[id], Math.floor(i / 25) * unit, (i % 25) * unit, unit, unit);
  }
  return c;
}

// The viewer and editor use the same palette, surface masks and sparse block offsets.
export function courseTiles(b: Uint8Array, lib: Library, px = viewer_course(b)) {
  const pal = lib.get("PRESENT/CONBLOCK.PCX")!.subarray(-768);
  const patterns = ["SURFACE", "PARALLAX"].map((name, i) => {
    const bytes = lib.get("PRESENT/" + name + ".PCX"),
      choice = b[24 + i];
    if (!bytes) return null;
    return crop(pcx(bytes), 68 + (choice % 5) * 40, 116 + Math.floor(choice / 5) * 40, 32, 32);
  });
  const blocks = indexed(320, 1056, px, pal);
  const bc = blocks.getContext("2d")!;
  const im = bc.getImageData(0, 0, 320, 1056);
  for (let j = 0; j < px.length; j++) if (px[j] >= 252) im.data[j * 4 + 3] = 0;
  bc.putImageData(im, 0, 0);
  return Array.from({ length: 30 }, (_, id) => {
    const tile = canvas(96, 96),
      tc = tile.getContext("2d")!,
      pat = patterns[+(id === 6)];
    tc.fillStyle = tc.createPattern(pat ?? crop(blocks, 0, 0, 32, 32), "repeat")!;
    tc.fillRect(0, 0, 96, 96);
    const n = id >= 25 ? id + 1 : id;
    tc.drawImage(blocks, 32 + (n % 3) * 96, Math.floor(n / 3) * 96, 96, 96, 0, 0, 96, 96);
    return tile;
  });
}
export function film(a: Asset, b: Uint8Array) {
  const bytes = viewer_film(b, a.path),
    pal = bytes.subarray(0, 768);
  const frames: HTMLCanvasElement[] = [];
  for (let p = 768; p < bytes.length; ) {
    const w = word(bytes, p),
      h = word(bytes, p + 2);
    p += 4;
    frames.push(indexed(w, h, bytes.subarray(p, p + w * h), pal));
    p += w * h;
  }
  if (!frames.length) throw Error("No frames");
  return frames;
}

export async function picture(
  a: Asset,
  lib: Library,
  layer: Layer = "Artwork",
  thumb = false,
  transparent = false,
) {
  const b = lib.get(a.path)!;
  if (a.track) return map(a, lib, layer, thumb);
  if (a.kind === "Courses") return course(b, lib, layer, thumb);
  if (a.kind === "Videos") {
    const frames = film(a, b);
    return frames[Math.floor(frames.length * 0.6)];
  }
  if (a.group === "Directions") {
    if (b.length !== 4 + 2 * b[1] * b[3] || b[1] * b[3] > 30000) throw Error("Invalid directions");
    const scale = thumb ? 6 : 24,
      c = canvas(b[1] * scale, b[3] * scale);
    arrows(c, b, scale);
    return c;
  }
  if (a.group === "Surfaces") {
    const c = canvas(768, 768),
      ctx = c.getContext("2d")!;
    for (let i = 0; i < 256; i++) collision(ctx, b, i, (i % 16) * 48, Math.floor(i / 16) * 48, 12);
    return c;
  }
  if (a.path.endsWith(".BMP")) {
    const bitmap = await createImageBitmap(new Blob([b.slice()], { type: "image/bmp" }));
    const c = canvas(bitmap.width, bitmap.height);
    c.getContext("2d")!.drawImage(bitmap, 0, 0);
    bitmap.close();
    return c;
  }
  const spr = a.kind === "Sprites",
    c = pcx(b, transparent || (thumb && spr) ? 0 : -1);
  if (!thumb) return c;
  if (spr && a.group === "Vehicles") {
    const size = /DUMPERFR|DRAGSTER|MONSTERF/.test(a.path) ? 32 : 24;
    return crop(c, size * 4, 0, size, size);
  }
  if (a.group === "Vehicles") return crop(c, 0, 0, 320, 184);
  if (a.path.match(/\/FACES\d/)) return crop(c, 0, 0, 192, 48);
  if (a.group === "Tilesets") return crop(c, 0, 0, c.width, 224);
  return c;
}

export function vehicleFrames(a: Asset, c: HTMLCanvasElement) {
  const size = /DUMPERFR|DRAGSTER|MONSTERF/.test(a.path) ? 32 : 24;
  // The vehicle sheet contains a quarter turn. The game mirrors it to
  // produce the other directions. Keep the extra poses in the sheet view.
  return Array.from({ length: 32 }, (_, i) => {
    const phase = i % 16;
    const turn = crop(c, Math.min(phase, 16 - phase) * size, 0, size, size);
    if (i <= 8) return turn;
    const result = canvas(size, size),
      ctx = result.getContext("2d")!;
    ctx.translate(size / 2, size / 2);
    ctx.scale(i > 16 ? -1 : 1, i > 8 && i < 24 ? -1 : 1);
    ctx.drawImage(turn, -size / 2, -size / 2);
    return result;
  });
}

export function inspect(a: Asset, b: Uint8Array, x: number, y: number, lib: Library) {
  if (a.track) {
    const unit = /MINI/.test(a.track.sheet) ? 16 : 32,
      tx = Math.floor(x / unit),
      ty = Math.floor(y / unit);
    const i = tx * b[3] + ty,
      t = b[4 + 2 * b[1] * b[3] + i * 2];
    const code = lib.get(a.track.collision)?.[
      t * 16 + Math.floor(((y % unit) * 4) / unit) * 4 + Math.floor(((x % unit) * 4) / unit)
    ];
    const dir = directions(a, lib);
    return (
      "Tile " +
      tx +
      ", " +
      ty +
      " · Art " +
      word(b, 4 + i * 2) +
      " · Surface " +
      (code ?? "–") +
      (dir ? " · CPU " + dir[4 + dir[1] * dir[3] + i] : "")
    );
  }
  if (a.group === "Surfaces") {
    const t = Math.floor(y / 48) * 16 + Math.floor(x / 48);
    return (
      "Tile " +
      t +
      " · Code " +
      b[t * 16 + Math.floor((y % 48) / 12) * 4 + Math.floor((x % 48) / 12)]
    );
  }
  if (a.group === "Directions")
    return "CPU direction " + b[4 + b[1] * b[3] + Math.floor(x / 24) * b[3] + Math.floor(y / 24)];
  if (a.group === "Tilesets") return "Tile " + (Math.floor(y / 32) * 10 + Math.floor(x / 32));
  return "";
}
