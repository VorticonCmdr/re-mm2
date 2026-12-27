import { $, el } from "../viewer/ui";
import {
  circuit,
  steering,
  line,
  rectangle,
  region,
  type Layer,
  type Point,
  type TrackDocument,
} from "./model";
import { Tiles } from "./tiles";

export type Tool =
  | "Brush"
  | "Pick"
  | "Fill"
  | "Rectangle"
  | "Line"
  | "Stamp"
  | "Restore"
  | "Pan"
  | "Circuit"
  | "Steer";
type Drag = { from: Point; last: Point; tool: Tool };
type Stamp = { x: number; y: number; id: number; surface: number }[];
type Events = {
  change: () => void;
  pick: (id: number) => void;
  inspect: (point?: Point) => void;
  toast: (message: string) => void;
  zoom: (value: number) => void;
};
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, hi));
const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);
const board = $<HTMLCanvasElement>("#board"),
  mini = $<HTMLCanvasElement>("#mini");

export class Board {
  doc!: TrackDocument;
  tiles!: Tiles;
  tool: Tool = "Brush";
  layer: Layer = "art";
  ids = { art: 0, surface: 0, cpu: 1 };
  visible = { art: true, surface: false, cpu: false };
  linked = false;
  grid = false;
  changes = false;
  original = false;
  space = false;
  stamp?: Stamp;
  private scale = 32;
  private x = 0;
  private y = 0;
  private hover?: Point;
  private frame = 0;
  private drag?: Drag;
  private pointers = new Map<number, Point>();
  readonly overview = el("canvas");
  constructor(private events: Events) {
    new ResizeObserver(() => this.refresh()).observe(board);
    board.oncontextmenu = (e) => e.preventDefault();
    board.onwheel = (e) => {
      e.preventDefault();
      if (this.doc && !this.drag)
        this.zoom(
          Math.exp(-clamp(e.deltaY * (e.ctrlKey ? 0.009 : 0.002), -0.45, 0.45)),
          this.local(e),
        );
    };
    board.onpointerdown = (e) => this.down(e);
    board.onpointermove = (e) => this.move(e);
    board.onpointerup = (e) => this.up(e);
    board.onlostpointercapture = (e) => {
      if (this.pointers.delete(e.pointerId)) this.cancel();
    };
    board.onpointercancel = (e) => {
      this.pointers.delete(e.pointerId);
      this.cancel();
    };
    board.onpointerleave = () => {
      this.hover = undefined;
      this.events.inspect();
      this.refresh();
    };
    const seek = (e: PointerEvent) => {
      const r = mini.getBoundingClientRect();
      this.x = ((e.clientX - r.left) / r.width) * this.doc.w;
      this.y = ((e.clientY - r.top) / r.height) * this.doc.h;
      this.refresh();
    };
    mini.onpointerdown = (e) => {
      mini.setPointerCapture(e.pointerId);
      seek(e);
    };
    mini.onpointermove = (e) => {
      if (mini.hasPointerCapture(e.pointerId)) seek(e);
    };
  }
  open(tiles: Tiles, doc: TrackDocument) {
    this.cancel();
    this.tiles = tiles;
    this.doc = doc;
    this.layer = "art";
    this.tool = "Brush";
    this.stamp = undefined;
    this.visible = { art: true, surface: false, cpu: false };
    this.linked = this.original = false;
    const popular = [...tiles.used].sort((a, b) => b[1] - a[1]);
    this.ids = { art: doc.course ? 1 : (popular[1]?.[0] ?? popular[0][0]), surface: 0, cpu: 1 };
    this.hover = undefined;
    const k = doc.course ? 24 : 6;
    this.overview.width = doc.w * k;
    this.overview.height = doc.h * k;
    const s = Math.min(148 / doc.w, 112 / doc.h);
    mini.width = Math.max(1, Math.round(doc.w * s));
    mini.height = Math.max(1, Math.round(doc.h * s));
    this.fit();
    this.scale = Math.min(
      tiles.unit * 2,
      Math.max(this.scale, doc.course ? this.scale : board.clientWidth < 700 ? 22 : 32),
    );
    this.refresh();
  }
  updateMini() {
    const d = this.doc,
      c = this.overview.getContext("2d")!;
    c.clearRect(0, 0, this.overview.width, this.overview.height);
    for (let i = 0; i < d.count; i++) {
      const { x, y } = d.point(i);
      const k = this.overview.width / d.w;
      c.drawImage(this.tiles.get("art", d.read(i, "art", this.original)), x * k, y * k, k, k);
    }
    this.refresh();
  }
  private drawMini() {
    const c = mini.getContext("2d")!,
      d = this.doc;
    c.drawImage(this.overview, 0, 0, mini.width, mini.height);
    const w = board.clientWidth / this.scale,
      h = board.clientHeight / this.scale;
    const x = ((this.x - w / 2) * mini.width) / d.w,
      y = ((this.y - h / 2) * mini.height) / d.h;
    const r = (w * mini.width) / d.w,
      b = (h * mini.height) / d.h;
    c.fillStyle = "#07091690";
    c.beginPath();
    c.rect(0, 0, mini.width, mini.height);
    c.rect(x, y, r, b);
    c.fill("evenodd");
    c.strokeStyle = "#ffdc59";
    c.lineWidth = 2;
    c.strokeRect(x, y, r, b);
  }
  get camera() {
    return { x: this.x, y: this.y, scale: this.scale };
  }
  set camera(v: { x: number; y: number; scale: number }) {
    this.x = v.x;
    this.y = v.y;
    this.scale = v.scale;
    this.refresh();
  }
  fit() {
    this.x = this.doc.w / 2;
    this.y = this.doc.h / 2;
    this.scale = Math.max(
      1,
      Math.floor(
        Math.min(
          (board.clientWidth - (board.clientWidth <= 530 ? 28 : 148)) / this.doc.w,
          (board.clientHeight - (board.clientWidth <= 530 ? 230 : 148)) / this.doc.h,
        ),
      ),
    );
    this.refresh();
  }
  start() {
    const d = this.doc,
      t = this.tiles.entry.asset.track;
    if (t && t.number >= 0) {
      this.x = t.x / 32;
      this.y = t.y / 32;
    } else if (d.course) {
      let i = 0;
      while (i < d.count && d.read(i, "art") !== 0) i++;
      if (i === d.count) return this.events.toast("Place a start block first");
      this.x = d.point(i).x + 0.5;
      this.y = d.point(i).y + 0.5;
    } else return this.events.toast("No known start position");
    this.scale = d.course ? 96 : 64;
    this.refresh();
  }
  actualSize() {
    this.scale = this.tiles.unit;
    this.refresh();
  }
  zoom(factor: number, p?: Point) {
    const was = this.scale;
    this.scale = clamp(was * factor, 1, this.tiles.unit * 10);
    if (p) {
      this.x += (p.x - board.clientWidth / 2) * (1 / was - 1 / this.scale);
      this.y += (p.y - board.clientHeight / 2) * (1 / was - 1 / this.scale);
    }
    this.hover = undefined;
    this.events.inspect();
    this.refresh();
  }
  refresh() {
    if (!this.frame && this.doc)
      this.frame = requestAnimationFrame(() => {
        this.frame = 0;
        this.draw();
      });
  }
  get active() {
    return !!this.drag;
  }
  cancel() {
    this.doc?.cancel();
    this.drag = undefined;
    this.refresh();
  }
  private local(e: MouseEvent) {
    const box = board.getBoundingClientRect();
    return { x: e.clientX - box.left, y: e.clientY - box.top };
  }
  private cell(p: Point) {
    return {
      x: Math.floor(this.x + (p.x - board.clientWidth / 2) / this.scale),
      y: Math.floor(this.y + (p.y - board.clientHeight / 2) / this.scale),
    };
  }
  private put(p: Point, tool: Tool) {
    const d = this.doc,
      l = this.layer;
    const place = (x: number, y: number, id: number, surface?: number) => {
      if (!d.editable(x, y)) return;
      const i = d.index(x, y);
      d.paint(i, l, tool === "Restore" ? d.read(i, l, true) : id);
      if (this.linked && l === "art" && !d.course) {
        const s =
          tool === "Restore"
            ? d.read(i, "surface", true)
            : (surface ?? this.tiles.surfacePairs.get(id));
        if (s !== undefined) d.paint(i, "surface", s);
      }
    };
    if (this.stamp && tool === "Brush")
      for (const v of this.stamp) place(v.x + p.x, v.y + p.y, v.id, v.surface);
    else place(p.x, p.y, this.ids[l]);
  }
  private down(e: PointerEvent) {
    if (!this.doc || e.button > 2) return;
    const local = this.local(e),
      p = this.cell(local),
      d = this.doc;
    board.focus({ preventScroll: true });
    board.setPointerCapture(e.pointerId);
    this.pointers.set(e.pointerId, local);
    if (this.pointers.size > 1) {
      this.cancel();
      return;
    }
    const tool =
      this.space || e.button === 1
        ? "Pan"
        : e.altKey || e.button === 2
          ? "Pick"
          : this.original || !d.inside(p.x, p.y)
            ? "Pan"
            : this.tool;
    if (tool === "Pick") {
      if (d.inside(p.x, p.y))
        this.events.pick(d.read(d.index(p.x, p.y), this.layer, this.original));
      return;
    }
    if (tool !== "Pan" && !d.editable(p.x, p.y))
      return this.events.toast("The outer course border is fixed");
    this.drag = { from: p, last: p, tool };
    if (tool === "Circuit" || tool === "Steer") {
      this.refresh();
      return;
    }
    if (tool === "Fill") {
      if (d.course && this.ids.art === 0) {
        this.cancel();
        return this.events.toast("Place the start with the brush");
      }
      for (const cell of region(d, p, this.layer)) this.put(cell, tool);
    } else if (tool !== "Stamp" && tool !== "Pan") this.put(p, tool);
    this.refresh();
  }
  private move(e: PointerEvent) {
    if (!this.doc) return;
    const d = this.doc,
      local = this.local(e),
      previous = this.pointers.get(e.pointerId);
    if (previous) this.pointers.set(e.pointerId, local);
    if (previous && this.pointers.size === 2) {
      const other = [...this.pointers.values()].find((p) => p !== local)!;
      this.x -= (local.x - previous.x) / 2 / this.scale;
      this.y -= (local.y - previous.y) / 2 / this.scale;
      this.zoom(distance(local, other) / Math.max(1, distance(previous, other)), {
        x: (local.x + other.x) / 2,
        y: (local.y + other.y) / 2,
      });
      return;
    }
    const p = this.cell(local),
      drag = this.drag;
    this.hover = d.inside(p.x, p.y) ? p : undefined;
    if (drag && previous) {
      if (drag.tool === "Pan") {
        this.x -= (local.x - previous.x) / this.scale;
        this.y -= (local.y - previous.y) / this.scale;
      } else if (drag.last.x !== p.x || drag.last.y !== p.y) {
        const edge = d.course ? 1 : 0;
        const end = { x: clamp(p.x, edge, d.w - edge - 1), y: clamp(p.y, edge, d.h - edge - 1) };
        if (
          !this.hover &&
          (drag.tool === "Brush" || drag.tool === "Restore" || drag.tool === "Steer")
        ) {
          this.refresh();
          return;
        }
        if (drag.tool === "Circuit") {
          d.cancel();
          circuit(d, drag.from, end);
        } else if (drag.tool === "Steer") {
          if (drag.last.x !== end.x || drag.last.y !== end.y) {
            const id = steering(drag.last, end, this.ids.cpu > 32);
            for (const pt of line(drag.last, end)) d.paint(d.index(pt.x, pt.y), "cpu", id);
          }
        } else if (drag.tool === "Rectangle" || drag.tool === "Line") {
          d.cancel();
          for (const pt of (drag.tool === "Line" ? line : rectangle)(drag.from, end))
            this.put(pt, drag.tool);
        } else if (drag.tool === "Brush" || drag.tool === "Restore") {
          for (const pt of line(drag.last, end)) this.put(pt, drag.tool);
        }
        drag.last = end;
      }
    }
    this.events.inspect(this.hover);
    this.refresh();
  }
  private up(e: PointerEvent) {
    if (!this.pointers.delete(e.pointerId) || !this.drag) return;
    const { tool, from, last } = this.drag,
      d = this.doc;
    this.drag = undefined;
    if (tool === "Stamp") {
      const ox = Math.min(from.x, last.x),
        oy = Math.min(from.y, last.y);
      this.stamp = rectangle(from, last).map(({ x, y }) => {
        const i = d.index(x, y);
        return { x: x - ox, y: y - oy, id: d.read(i, this.layer), surface: d.read(i, "surface") };
      });
      this.tool = "Brush";
      this.events.toast(
        "Copied " +
          (Math.abs(last.x - from.x) + 1) +
          " × " +
          (Math.abs(last.y - from.y) + 1) +
          " · Click to stamp, Esc to clear",
      );
      this.events.change();
    } else if (d.commit(tool)) this.events.change();
    else if (tool === "Circuit")
      this.events.toast("Drag a box at least three blocks wide and tall");
    else if (tool === "Steer") this.events.toast("Drag along the driving line to paint headings");
    this.refresh();
  }
  private draw() {
    const d = this.doc,
      s = this.scale,
      w = board.clientWidth,
      h = board.clientHeight,
      ratio = devicePixelRatio;
    if (board.width !== Math.round(w * ratio) || board.height !== Math.round(h * ratio)) {
      board.width = Math.round(w * ratio);
      board.height = Math.round(h * ratio);
    }
    const c = board.getContext("2d")!;
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    c.imageSmoothingEnabled = false;
    c.clearRect(0, 0, w, h);
    this.x = clamp(this.x, 0, d.w);
    this.y = clamp(this.y, 0, d.h);
    const X = (x: number) => Math.round(w / 2 + (x - this.x) * s),
      Y = (y: number) => Math.round(h / 2 + (y - this.y) * s);
    const { art, surface, cpu } = this.visible;
    const start = this.cell({ x: 0, y: 0 }),
      end = this.cell({ x: w, y: h });
    const paint = (x: number, y: number, l: Layer, id: number, opacity = 1) => {
      c.globalAlpha = opacity;
      c.drawImage(this.tiles.get(l, id), X(x), Y(y), X(x + 1) - X(x), Y(y + 1) - Y(y));
      c.globalAlpha = 1;
    };
    for (let x = Math.max(0, start.x); x <= Math.min(d.w - 1, end.x); x++)
      for (let y = Math.max(0, start.y); y <= Math.min(d.h - 1, end.y); y++) {
        const i = d.index(x, y);
        if (art) paint(x, y, "art", d.read(i, "art", this.original), cpu ? 0.54 : 1);
        if (surface) paint(x, y, "surface", d.read(i, "surface", this.original), art ? 0.69 : 1);
        if (cpu && d.read(i, "cpu", this.original))
          paint(x, y, "cpu", d.read(i, "cpu", this.original));
        if (this.grid && s >= 7) {
          c.strokeStyle = "#0a0b1866";
          c.lineWidth = 1;
          c.strokeRect(X(x) + 0.5, Y(y) + 0.5, X(x + 1) - X(x), Y(y + 1) - Y(y));
        }
        if (
          !this.original &&
          this.changes &&
          (d.different(i, "art") || d.different(i, "surface") || d.different(i, "cpu"))
        ) {
          c.fillStyle = "#ffdd522e";
          c.fillRect(X(x), Y(y), s, s);
          c.lineWidth = 2;
          c.strokeStyle = "#ffe14b";
          c.strokeRect(X(x) + 1, Y(y) + 1, s - 2, s - 2);
        }
      }
    const p = this.hover,
      t = this.tool,
      drag = this.drag;
    board.style.cursor =
      drag?.tool === "Pan"
        ? "grabbing"
        : this.space || t === "Pan" || this.original
          ? "grab"
          : t === "Pick"
            ? "copy"
            : "crosshair";
    if (drag?.tool === "Circuit") {
      const length =
        (Math.abs(drag.last.x - drag.from.x) + Math.abs(drag.last.y - drag.from.y)) * 2;
      if (length) {
        const x = clamp(X(drag.last.x) + 16, 10, w - 160),
          y = clamp(Y(drag.last.y) - 40, 10, h - 40);
        c.fillStyle = "#15161c";
        c.fillRect(x, y, 148, 30);
        c.font = "600 12px Inter";
        c.fillStyle = d.route > 0 ? "#80debf" : "#ffce42";
        c.fillText(length + " blocks · " + (d.route > 0 ? "Valid loop" : "Draft"), x + 10, y + 19);
      }
    }
    if (p && !this.space && !this.original && t !== "Pan" && drag?.tool !== "Pan") {
      let x = p.x,
        y = p.y,
        ex = x + 1,
        ey = y + 1;
      if (drag?.tool === "Stamp") {
        x = Math.min(x, drag.from.x);
        y = Math.min(y, drag.from.y);
        ex = Math.max(ex, drag.from.x + 1);
        ey = Math.max(ey, drag.from.y + 1);
      } else if (t === "Brush" && !drag) {
        if (this.stamp)
          for (const v of this.stamp) {
            if (d.editable(x + v.x, y + v.y)) paint(x + v.x, y + v.y, this.layer, v.id, 0.7);
            ex = Math.max(ex, x + v.x + 1);
            ey = Math.max(ey, y + v.y + 1);
          }
        else if (d.editable(x, y)) paint(x, y, this.layer, this.ids[this.layer], 0.68);
      }
      for (const width of [4, 2]) {
        c.lineWidth = width;
        c.strokeStyle = width === 4 ? "#101316" : "#ffdc4c";
        c.strokeRect(X(x), Y(y), X(ex) - X(x), Y(ey) - Y(y));
      }
    }
    this.drawMini();
    this.events.zoom(Math.round((100 * s) / this.tiles.unit));
  }
}
