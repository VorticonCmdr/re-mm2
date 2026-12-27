import { canvas, pcx, courseTiles } from "../viewer/render";
import { basename } from "../viewer/files";
import { documentFor, type Entry } from "./library";
import { type Layer } from "./model";

export const blockNames = [
  "Start",
  "Vertical",
  "Horizontal",
  "Turn /",
  "Turn \\",
  "Plain surface",
  "Hole",
  "Jump ramp",
];
export function surfaceName(v: number) {
  if (v === 255) return "Floor";
  if (v < 32) return "Slope";
  if (v < 36) return ["Wall", "Hole", "Bump", "Ramp"][v - 32];
  if (v < 56) return "Angled wall";
  if (v < 60) return "Track hazard";
  if (v < 63) return ["Slippery", "Conveyor", "Launcher"][v - 60];
  if (v < 68) return "Explosion";
  return v === 68 ? "Heat" : v === 69 ? "Speed limit" : "Code " + v;
}
const colors: Record<string, string> = {
  Floor: "#33485e",
  Wall: "#ff716c",
  "Angled wall": "#ff716c",
  Hole: "#161626",
  Slope: "#73ceff",
  Bump: "#ffba56",
  Ramp: "#ffd55d",
  Slippery: "#94eeee",
  Conveyor: "#4cd6aa",
  Explosion: "#eb5099",
  Heat: "#e78963",
  Launcher: "#ba91ff",
};
export function heading(id: number) {
  if (!id) return "No direction";
  if (id > 64) return "Unused code " + id;
  return ((id - 1) % 32) * 11.25 + "° · " + (id > 32 ? "Coast" : "Drive");
}
function numberTile(id: number) {
  const c = canvas(48, 48),
    ctx = c.getContext("2d")!;
  ctx.fillStyle = "hsl(" + id * 137 + " 31% 26%)";
  ctx.fillRect(0, 0, 48, 48);
  ctx.font = "bold 15px monospace";
  ctx.fillStyle = "#fff";
  ctx.textAlign = "center";
  ctx.fillText(String(id), 24, 29);
  return c;
}
export function arrow(id: number) {
  const c = canvas(40, 40),
    ctx = c.getContext("2d")!;
  if (!id) return c;
  ctx.translate(20, 20);
  ctx.rotate(((id - 1) * Math.PI) / 16);
  ctx.fillStyle = id > 64 ? "#ff5362" : id > 32 ? "#ffca4c" : "#67f1eb";
  ctx.strokeStyle = "#121826";
  ctx.lineWidth = 2.5;
  const path = new Path2D("M0 -16L13 0H5V14H-5V0H-13Z");
  ctx.stroke(path);
  ctx.fill(path);
  return c;
}

export class Tiles {
  private fallback = new Map<string, HTMLCanvasElement>();
  readonly art: HTMLCanvasElement[] = [];
  readonly surfaces: HTMLCanvasElement[] = [];
  readonly arrows = Array.from({ length: 65 }, (_, i) => arrow(i));
  readonly used = new Map<number, number>();
  readonly surfacePairs = new Map<number, number>();
  readonly sheet: string;
  readonly unit: number;
  readonly collision?: Uint8Array;
  readonly numeric: boolean;
  constructor(readonly entry: Entry) {
    const d = documentFor(entry),
      t = entry.asset.track,
      lib = entry.lib;
    this.unit = d.course ? 96 : /MINI/.test(t!.sheet) ? 16 : 32;
    this.sheet = d.course ? "Course blocks" : basename(t!.sheet);
    const raw = lib.get(t?.sheet || "");
    this.collision = lib.get(t?.collision || "");
    this.numeric = d.course ? !lib.has("PRESENT/CONBLOCK.PCX") : !raw;
    if (d.course) {
      if (!this.numeric) this.art.push(...courseTiles(d.export(), lib));
      else for (let i = 0; i < 30; i++) this.art.push(numberTile(i));
    } else if (raw) {
      const src = pcx(raw, 0),
        u = this.unit;
      if (src.width !== 320 || src.height < 32)
        throw Error("Choose a 320-pixel-wide GRFS tileset.");
      for (let i = 0; i < Math.floor(src.height / 32) * 10; i++) {
        const c = canvas(u, u),
          ctx = c.getContext("2d")!;
        if (src.height >= 832) ctx.drawImage(src, 192, 800, u, u, 0, 0, u, u);
        ctx.drawImage(src, (i % 10) * 32, Math.floor(i / 10) * 32, u, u, 0, 0, u, u);
        this.art.push(c);
      }
    } else for (let i = 0; i < 380; i++) this.art.push(numberTile(i));
    if (!d.course)
      for (let id = 0; id < 256; id++) {
        if (this.collision?.length !== 4096) {
          this.surfaces.push(numberTile(id));
          continue;
        }
        const c = canvas(32, 32),
          ctx = c.getContext("2d")!;
        for (let i = 0; i < 16; i++) {
          ctx.fillStyle = colors[surfaceName(this.collision[id * 16 + i])] ?? "#b582ef";
          ctx.fillRect((i % 4) * 8, Math.floor(i / 4) * 8, 8, 8);
        }
        this.surfaces.push(c);
      }
    // A picture can appear with multiple surfaces. Suggest its most common
    // pairing in the source only when the user explicitly enables linking.
    const counts = new Map<number, Map<number, number>>();
    for (let i = 0; i < d.count; i++) {
      const a = d.read(i, "art", true),
        s = d.read(i, "surface", true);
      this.used.set(a, (this.used.get(a) ?? 0) + 1);
      const uses = counts.get(a) ?? new Map<number, number>();
      uses.set(s, (uses.get(s) ?? 0) + 1);
      counts.set(a, uses);
    }
    for (const [a, uses] of counts)
      this.surfacePairs.set(a, [...uses].sort((a, b) => b[1] - a[1])[0][0]);
  }
  get(layer: Layer, id: number) {
    const tiles = layer === "art" ? this.art : layer === "surface" ? this.surfaces : this.arrows;
    if (!tiles[id]) {
      const k = layer + id;
      if (!this.fallback.has(k)) this.fallback.set(k, layer === "cpu" ? arrow(id) : numberTile(id));
      return this.fallback.get(k)!;
    }
    return tiles[id];
  }
  description(layer: Layer, id: number) {
    if (layer === "cpu") return heading(id);
    if (layer === "art")
      return this.entry.asset.track
        ? "Tile " + id
        : (blockNames[id] ??
            (id >= 19 && id <= 24
              ? (id < 22 ? "Vertical " : "Horizontal ") + id
              : "Scenery " + id));
    const codes = this.collision?.subarray(id * 16, id * 16 + 16);
    return codes ? [...new Set(Array.from(codes, surfaceName))].join(" / ") : "Surface " + id;
  }
}
