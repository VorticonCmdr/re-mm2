import { editor_route } from "../../wasm/mm2_web";
import { word, ascii } from "../viewer/files";

export type Layer = "art" | "surface" | "cpu";
export type Point = { x: number; y: number };
export type Part = "map" | "cpu";
export type CourseSettings = {
  name: string;
  weather: number;
  speed: number;
  grip: number;
  acceleration: number;
};
export type Cell = { art: number; surface: number; cpu: number };
export const HEADER = 0x304c,
  BLOCKS = 0x1b;
type Patch = { offset: number; from: number; to: number };
type Stroke = { label: string; patches: Patch[] };

export function validateMap(b: Uint8Array, direction = false) {
  const w = b[1],
    h = b[3];
  // DOS reads only the low byte of each dimension. Never rewrite the header.
  if (!w || !h || b.length !== 4 + w * h * (direction ? 2 : 4))
    throw Error(
      "Invalid " +
        (direction ? "direction" : "WRD") +
        " file. Its dimensions and length must agree.",
    );
  return { w, h };
}

export function validateCourse(b: Uint8Array) {
  if (
    b.length <= HEADER ||
    b.length > HEADER + 2 * 320 * 1056 ||
    b.subarray(BLOCKS, BLOCKS + 625).some((id) => id > 29)
  )
    throw Error("Invalid course header or grid.");
  let count = 0;
  for (let i = HEADER + 1; i < b.length; i += 2) count += b[i];
  if (count !== 320 * 1056) throw Error("Invalid course block picture.");
}

// Offsets below refer to a private, byte-for-byte copy of the input(s).
// A stroke records only bytes touched, even when a cell is painted repeatedly.
export class TrackDocument {
  readonly w: number;
  readonly h: number;
  readonly length: number;
  readonly hasCPU: boolean;
  readonly original: Uint8Array;
  private bytes: Uint8Array;
  private pending = new Map<number, number>();
  private past: Stroke[] = [];
  private future: Stroke[] = [];
  private saved = new Map<Part, Uint8Array>();
  constructor(
    readonly course: boolean,
    map: Uint8Array,
    cpu?: Uint8Array,
  ) {
    if (course) validateCourse(map);
    const { w, h } = course ? { w: 25, h: 25 } : validateMap(map);
    if (cpu) {
      const size = validateMap(cpu, true);
      if (course || size.w !== w || size.h !== h)
        throw Error("The CPU file must match this map’s dimensions.");
    }
    this.w = w;
    this.h = h;
    this.length = map.length;
    this.hasCPU = !!cpu;
    this.original = new Uint8Array(map.length + (cpu?.length ?? 0));
    this.original.set(map);
    if (cpu) this.original.set(cpu, map.length);
    this.bytes = this.original.slice();
  }
  get count() {
    return this.w * this.h;
  }
  get undoLabel() {
    return this.past.at(-1)?.label;
  }
  get redoLabel() {
    return this.future.at(-1)?.label;
  }
  get editing() {
    return this.pending.size > 0;
  }
  get parts(): Part[] {
    return this.hasCPU ? ["map", "cpu"] : ["map"];
  }
  private view(part: Part, original = false) {
    const src = original ? this.original : this.bytes;
    return part === "map" ? src.subarray(0, this.length) : src.subarray(this.length);
  }
  export(part: Part = "map") {
    return this.view(part).slice();
  }
  changed(part: Part) {
    const a = this.view(part),
      b = this.view(part, true);
    let count = 0;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) count++;
    return count;
  }
  markExported(part: Part) {
    this.saved.set(part, this.export(part));
  }
  get unexported() {
    return this.parts.some((part) => {
      const prev = this.saved.get(part) ?? this.view(part, true);
      return this.view(part).some((v, i) => v !== prev[i]);
    });
  }
  index(x: number, y: number) {
    return x * this.h + y;
  }
  point(i: number) {
    return { x: Math.floor(i / this.h), y: i % this.h };
  }
  inside(x: number, y: number) {
    return x >= 0 && y >= 0 && x < this.w && y < this.h;
  }
  editable(x: number, y: number) {
    return this.inside(x, y) && (!this.course || (x > 0 && x < 24 && y > 0 && y < 24));
  }
  private offset(i: number, layer: Layer) {
    if (this.course) return BLOCKS + i;
    if (layer === "cpu") return this.length + 4 + this.count + i;
    return 4 + 2 * (i + (layer === "surface" ? this.count : 0));
  }
  read(i: number, layer: Layer, original = false) {
    if ((layer === "cpu" && !this.hasCPU) || (this.course && layer !== "art")) return 0;
    const b = original ? this.original : this.bytes,
      p = this.offset(i, layer);
    return layer === "art" && !this.course ? word(b, p) : b[p];
  }
  cell(i: number): Cell {
    return { art: this.read(i, "art"), surface: this.read(i, "surface"), cpu: this.read(i, "cpu") };
  }
  different(i: number, layer: Layer) {
    return this.read(i, layer) !== this.read(i, layer, true);
  }
  private byte(p: number, value: number) {
    if (this.bytes[p] === value) return;
    if (!this.pending.has(p)) this.pending.set(p, this.bytes[p]);
    this.bytes[p] = value;
  }
  private putWord(p: number, value: number) {
    this.byte(p, value & 255);
    this.byte(p + 1, value >>> 8);
  }
  paint(i: number, layer: Layer, id: number) {
    const { x, y } = this.point(i);
    if (
      !Number.isInteger(i) ||
      !this.editable(x, y) ||
      (this.course && layer !== "art") ||
      (layer === "cpu" && !this.hasCPU)
    )
      return;
    if (!Number.isInteger(id) || id < 0 || id > (this.course ? 29 : layer === "art" ? 65535 : 255))
      throw Error("Invalid tile.");
    if (this.course && id === 0) {
      for (let j = 0; j < this.count; j++)
        if (j !== i && this.read(j, "art") === 0) this.byte(BLOCKS + j, 5);
    }
    const p = this.offset(i, layer);
    if (!this.course && layer === "art") this.putWord(p, id);
    else this.byte(p, id); // preserve ignored surface high byte and historical 1PLMAPS picture
  }
  get route() {
    if (!this.course) return 0;
    const cells = this.bytes.subarray(BLOCKS, BLOCKS + 625);
    const hasCar = this.bytes.subarray(0x28c, 0x28c + 576).some((v) => v !== 0);
    return editor_route(cells, hasCar);
  }
  get settings(): CourseSettings {
    return {
      name: ascii(this.bytes, 0, 16),
      weather: this.bytes[16],
      speed: word(this.bytes, 17) / 2 - 56,
      acceleration: this.bytes[19],
      grip: this.bytes[20],
    };
  }
  changeSettings(s: CourseSettings) {
    if (!this.course) throw Error("Select a Construction Kit course first.");
    const prev = this.settings;
    if (s.name !== prev.name) {
      if (!/^[A-Z0-9 ]{1,16}$/.test(s.name) || !s.name.trim())
        throw Error("Use 1–16 letters, digits or spaces.");
    }
    for (const [key, min, max] of [
      ["speed", 50, 200],
      ["weather", 0, 3],
      ["grip", 1, 9],
      ["acceleration", 1, 9],
    ] as const) {
      const v = s[key];
      if (v !== prev[key] && (!Number.isInteger(v) || v < min || v > max))
        throw Error("Check " + key + " (" + min + "–" + max + ").");
    }
    if (s.name !== prev.name)
      for (let i = 0; i < 16; i++) this.byte(i, s.name.padEnd(16).charCodeAt(i));
    this.byte(16, s.weather);
    this.putWord(17, (s.speed + 56) * 2);
    this.byte(19, s.acceleration);
    this.byte(20, s.grip);
    this.commit("Course settings");
  }
  commit(label: string) {
    if (this.course && [...this.pending.keys()].some((i) => i >= BLOCKS && i < BLOCKS + 625)) {
      const edited = this.bytes
        .subarray(BLOCKS, BLOCKS + 625)
        .some((v, i) => v !== this.original[BLOCKS + i]);
      const n = this.route;
      this.putWord(22, edited ? (n > 0 ? n : 0xffff) : word(this.original, 22));
    }
    const patches: Patch[] = [];
    for (const [offset, from] of this.pending) {
      const to = this.bytes[offset];
      if (from !== to) patches.push({ offset, from, to });
    }
    this.pending.clear();
    if (!patches.length) return false;
    this.past.push({ label, patches });
    if (this.past.length > 200) this.past.shift();
    this.future = [];
    return true;
  }
  cancel() {
    for (const [p, v] of this.pending) this.bytes[p] = v;
    this.pending.clear();
  }
  history(redo = false) {
    const stroke = (redo ? this.future : this.past).pop();
    if (!stroke) return;
    for (const { offset, from, to } of stroke.patches) this.bytes[offset] = redo ? to : from;
    (redo ? this.past : this.future).push(stroke);
  }
  reset() {
    for (let i = 0; i < this.original.length; i++) this.byte(i, this.original[i]);
    this.commit("Restore original");
  }
}

export function line(a: Point, b: Point) {
  const n = Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y));
  const points: Point[] = [];
  for (let i = 0; i <= n; i++)
    points.push({
      x: Math.round(a.x + ((b.x - a.x) * i) / (n || 1)),
      y: Math.round(a.y + ((b.y - a.y) * i) / (n || 1)),
    });
  return points;
}
export function rectangle(a: Point, b: Point) {
  const points: Point[] = [];
  for (let x = Math.min(a.x, b.x); x <= Math.max(a.x, b.x); x++)
    for (let y = Math.min(a.y, b.y); y <= Math.max(a.y, b.y); y++) points.push({ x, y });
  return points;
}
export function region(doc: TrackDocument, p: Point, layer: Layer) {
  const todo = [p],
    seen = new Set<number>(),
    points: Point[] = [];
  const id = doc.read(doc.index(p.x, p.y), layer);
  while (todo.length) {
    const { x, y } = todo.pop()!,
      i = doc.index(x, y);
    if (!doc.editable(x, y) || seen.has(i)) continue;
    seen.add(i);
    if (doc.read(i, layer) !== id) continue;
    points.push({ x, y });
    todo.push({ x: x - 1, y }, { x: x + 1, y }, { x, y: y - 1 }, { x, y: y + 1 });
  }
  return points;
}

// A circuit follows the DOS road walker clockwise. Start on the left straight,
// returning from below. Keep all scenery outside the perimeter intact.
export function circuit(d: TrackDocument, a: Point, b: Point) {
  if (!d.course) return;
  const left = Math.max(1, Math.min(a.x, b.x)),
    right = Math.min(23, Math.max(a.x, b.x));
  const top = Math.max(1, Math.min(a.y, b.y)),
    bottom = Math.min(23, Math.max(a.y, b.y));
  if (right - left < 2 || bottom - top < 2) return;
  const place = (x: number, y: number, id: number) => d.paint(d.index(x, y), "art", id);
  for (let x = left + 1; x < right; x++) {
    place(x, top, 2);
    place(x, bottom, 2);
  }
  for (let y = top + 1; y < bottom; y++) {
    place(left, y, 1);
    place(right, y, 1);
  }
  place(left, top, 3);
  place(right, top, 4);
  place(right, bottom, 3);
  place(left, bottom, 4);
  place(left, Math.floor((top + bottom) / 2), 0);
}

// Directions run clockwise from up, numbered 1–32. Bit 5 of the
// zero-based heading selects the slower set of entries.
export function steering(a: Point, b: Point, coast: boolean) {
  const angle = Math.atan2(b.x - a.x, a.y - b.y);
  return 1 + ((Math.round((angle * 16) / Math.PI) + 32) % 32) + (coast ? 32 : 0);
}
