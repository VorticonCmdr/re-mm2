import init from "../../wasm/mm2_web";
import {
  Pencil,
  Pipette,
  PaintBucket,
  Square,
  Slash,
  Stamp,
  Eraser,
  Hand,
  Grid3x3,
  Columns2,
  Scan,
  Plus,
  Minus,
  Crosshair,
  SlidersHorizontal,
  Image,
  Layers,
  Navigation,
  Eye,
  EyeOff,
  Undo2,
  Redo2,
  Download,
  Upload,
  Keyboard,
  ChevronDown,
  X,
  Search,
  Diamond,
  Route,
  FolderOpen,
  Map as MapIcon,
  PanelRight,
  type IconNode,
} from "lucide";
import { $, el, btn, icon } from "../viewer/ui";
import {
  picked,
  localFiles,
  readFiles,
  basename,
  type Library,
  type Source,
} from "../viewer/files";
import { canvas } from "../viewer/render";
import { Board, type Tool } from "./board";
import { Tiles } from "./tiles";
import { type Entry, entries, documentFor, importTracks, attachCPU, memorySource } from "./library";
import { type Layer, type Point, TrackDocument } from "./model";
import {
  modal,
  dialog,
  browse,
  error,
  nameOf,
  routeText,
  openDialog,
  settings,
  exportDialog,
  help,
} from "./dialogs";
import "./style.css";

const intro = $("#intro"),
  browseButton = $<HTMLButtonElement>("#browse"),
  tiles = $("#tiles"),
  side = $("aside");
let library: Library | undefined,
  list: Entry[] = [],
  current: Entry | undefined;
let timer = 0;
function toast(message: string) {
  clearTimeout(timer);
  const el = $("#toast");
  el.textContent = message;
  el.classList.add("show");
  timer = window.setTimeout(() => el.classList.remove("show"), 2600);
}
const cameras = new WeakMap<Entry, Board["camera"]>();
const board = new Board({
  change: changed,
  inspect,
  pick,
  toast,
  zoom: (n) => {
    zoom.textContent = n + "%";
  },
});
const tools: [Tool, IconNode, string, string][] = [
  ["Brush", Pencil, "b", "Drag to paint"],
  ["Pick", Pipette, "i", "Sample a tile"],
  ["Fill", PaintBucket, "g", "Fill connected tiles"],
  ["Line", Slash, "l", "Drag to draw a line"],
  ["Rectangle", Square, "r", "Drag to fill a rectangle"],
  ["Stamp", Stamp, "s", "Drag to copy an area"],
  ["Restore", Eraser, "e", "Drag to restore original cells"],
  ["Pan", Hand, "h", "Drag to pan"],
  ["Circuit", Route, "t", "Drag to build a complete loop"],
  ["Steer", Route, "t", "Drag in the driving direction"],
];
const layerList: [Layer, IconNode, string][] = [
  ["art", Image, "Artwork"],
  ["surface", Layers, "Surfaces"],
  ["cpu", Navigation, "CPU directions"],
];
const divider = () => el("span", "divider");
const toolButtons = tools.map(([name, shape, key, tip], i) => {
  const b = btn(name + " (" + key.toUpperCase() + ") · " + tip, shape, () => selectTool(name));
  if (i === 3 || i === 7) $("#toolbox").append(divider());
  $("#toolbox").append(b);
  return b;
});
function selectTool(t: Tool) {
  if (board.active) return;
  if (board.original && t !== "Pan") compare();
  board.tool = t;
  if (t !== "Brush") board.stamp = undefined;
  syncTools();
  brush();
  board.refresh();
}
function syncTools() {
  toolButtons.forEach((b, i) => {
    const name = tools[i][0];
    b.hidden =
      (name === "Circuit" && !board.doc.course) || (name === "Steer" && board.layer !== "cpu");
    b.setAttribute("aria-pressed", String(board.tool === name));
  });
  $("#hint").textContent = board.stamp
    ? "Click to stamp · Esc to clear"
    : board.tool === "Brush"
      ? "Right-click to pick   ·   Space to pan"
      : tools.find((t) => t[0] === board.tool)![3];
}
const undo = btn("Undo (Ctrl Z)", Undo2, () => historyStep()),
  redo = btn("Redo (Ctrl Shift Z)", Redo2, () => historyStep(true));
function historyStep(forward = false) {
  if (board.active || !current) return;
  const d = board.doc,
    label = forward ? d.redoLabel : d.undoLabel;
  if (!label) return;
  if (board.original) compare();
  d.history(forward);
  changed();
  toast((forward ? "Redid " : "Undid ") + label.toLowerCase());
}
$("#history").append(undo, redo);
undo.disabled = redo.disabled = true;
const switchPalette = btn("Show palette", PanelRight, () => side.classList.toggle("open"));
switchPalette.className = "mobile";
$("#hide").append(icon(X));
$("#hide").onclick = () => side.classList.remove("open");
const save = btn(
  "Export track (Ctrl S)",
  Download,
  () => {
    if (current && !board.active) exportDialog(current, changed, toast);
  },
  "Export",
);
save.className = "primary";
save.disabled = true;
const load = btn("Import tracks", Upload, openDialog, "Import");
load.className = "import";
const keyboard = btn("Keyboard shortcuts (?)", Keyboard, help);
keyboard.className = "keyboard";
$("#actions").append(keyboard, switchPalette, load, save);
browseButton.append(icon(ChevronDown, 16));
browseButton.onclick = () => browse(list, current, open, createCourse);
$("#diff").onclick = () => save.click();
const zoom = el("button", "zoom", "100%");
zoom.title = "Reset zoom to 100%";
zoom.onclick = () => board.actualSize();
function compare() {
  if (board.active) return;
  board.original = !board.original;
  const mode = $("#mode");
  mode.hidden = !board.original;
  mode.textContent = "Original · Read only   ×";
  original.setAttribute("aria-pressed", String(board.original));
  board.updateMini();
}
$("#mode").onclick = compare;
const grid = btn("Toggle grid (#)", Grid3x3, () => {
  board.grid = !board.grid;
  grid.setAttribute("aria-pressed", String(board.grid));
  board.refresh();
});
const original = btn("Compare with original (C)", Columns2, compare);
const changes = btn("Highlight changed cells (D)", Diamond, () => {
  board.changes = !board.changes;
  changes.setAttribute("aria-pressed", String(board.changes));
  board.refresh();
});
const view = el("div", "island");
view.id = "view";
view.append(grid, changes, original);
$("#workspace").append(view);
$("#display").append(
  btn("Zoom out (−)", Minus, () => board.zoom(0.8)),
  zoom,
  btn("Zoom in (+)", Plus, () => board.zoom(1.25)),
  divider(),
  btn("Fit track (F)", Scan, () => board.fit()),
  btn("Go to start", Crosshair, () => board.start()),
);
function inspect(p?: Point) {
  const d = board.doc;
  $("#position").textContent = p
    ? "X " + p.x + "   Y " + p.y
    : d
      ? d.w + " × " + d.h + " cells"
      : "";
  if (!p || !d) {
    $("#inspect").textContent = "";
    return;
  }
  const i = d.index(p.x, p.y),
    v = (l: Layer) => d.read(i, l, board.original);
  $("#inspect").textContent =
    "Tile " +
    v("art") +
    (d.course ? "" : "    Surface " + v("surface")) +
    (d.hasCPU ? "    CPU " + v("cpu") : "");
}
function changed() {
  if (!current) return;
  const d = board.doc;
  undo.disabled = !d.undoLabel;
  redo.disabled = !d.redoLabel;
  undo.title = "Undo " + (d.undoLabel ?? "") + " (Ctrl Z)";
  redo.title = "Redo " + (d.redoLabel ?? "") + " (Ctrl Shift Z)";
  const n = d.parts.reduce((sum, p) => sum + d.changed(p), 0);
  $("#trackName").textContent = nameOf(current);
  $("#fileName").textContent = basename(current.asset.path) + "  ·  " + d.w + " × " + d.h;
  $("#diff").textContent = n
    ? (d.unexported ? "●  " : "✓  ") + n + " byte" + (n === 1 ? "" : "s") + " changed"
    : "Byte-identical";
  $("#diff").classList.toggle("dirty", d.unexported);
  if (d.course) route();
  board.updateMini();
  syncTools();
  brush();
  if (filter === "Used") {
    const pos = tiles.scrollTop;
    palette();
    tiles.scrollTop = pos;
  }
  const cover = canvas(44, 40);
  const ctx = cover.getContext("2d")!;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(board.overview, 0, 0, 44, 40);
  $("#cover").replaceChildren(cover);
}
function route() {
  const d = board.doc;
  const check = btn(
    "Course settings",
    SlidersHorizontal,
    () => settings(d, changed),
    "Course settings",
  );
  const loop = btn(
    "Draw circuit (T)",
    Route,
    () => {
      selectTool("Circuit");
      side.classList.remove("open");
      toast("Drag a box to create a complete circuit");
    },
    "Draw circuit",
  );
  $("#rows").replaceChildren(check, loop, el("div", d.route > 0 ? "valid" : "warn", routeText(d)));
}
function layers() {
  if (board.doc.course) {
    route();
    return;
  }
  const rows = $("#rows");
  rows.replaceChildren();
  for (const [key, shape, label] of layerList) {
    const row = el("div", "row layer " + key + (key === board.layer ? " selected" : ""));
    const active = btn(label, shape, () => selectLayer(key), label);
    const toggle = btn(
      (board.visible[key] ? "Hide " : "Show ") + label,
      board.visible[key] ? Eye : EyeOff,
      () => {
        if (board.layer === key && key !== "art") selectLayer("art");
        else if (board.layer !== key) {
          board.visible[key] = !board.visible[key];
          layers();
          board.refresh();
        } else toast("Select another layer before hiding artwork");
      },
    );
    if (key === "cpu" && !board.doc.hasCPU) {
      active.disabled = toggle.disabled = true;
      active.title = toggle.title = "Import a matching 1PLMAPS file to edit directions";
    }
    row.append(active, toggle);
    rows.append(row);
  }
}
let filter = "All";
const query = el("input");
query.type = "search";
query.placeholder = "Find by tile ID";
query.setAttribute("aria-label", "Filter palette");
query.oninput = palette;
function selectLayer(l: Layer) {
  if (board.active || board.doc.course || (l === "cpu" && !board.doc.hasCPU)) return;
  board.layer = l;
  board.visible = { art: true, surface: l === "surface", cpu: l === "cpu" };
  board.stamp = undefined;
  selectTool("Brush");
  filter = l === "cpu" && board.ids.cpu > 32 ? "Coast" : l === "cpu" ? "Drive" : "All";
  query.value = "";
  layers();
  palette();
  board.refresh();
}
function thumb(l: Layer, id: number) {
  const src = board.tiles.get(l, id),
    c = canvas(src.width, src.height);
  c.getContext("2d")!.drawImage(src, 0, 0);
  return c;
}
function palette() {
  const t = board.tiles,
    l = board.layer,
    d = board.doc;
  $("#paletteTitle").textContent =
    l === "art"
      ? d.course
        ? "Course blocks"
        : "Tile palette"
      : l === "surface"
        ? "Surface masks"
        : "Headings";
  const options = l === "cpu" ? ["Drive", "Coast"] : ["All", "Used"];
  const row = el("div", "row segments");
  for (const value of options) {
    const b = el("button", value === filter ? "selected" : "", value);
    b.onclick = () => {
      filter = value;
      if (l === "cpu") {
        board.ids.cpu = ((Math.max(1, board.ids.cpu) - 1) % 32) + 1 + (value === "Coast" ? 32 : 0);
        brush();
        board.refresh();
      }
      palette();
    };
    row.append(b);
  }
  $("#paletteButtons").replaceChildren(row);
  if (!query.isConnected) {
    const search = el("label", "row");
    search.append(icon(Search, 15), query);
    $("#filter").replaceChildren(search);
  }
  query.placeholder =
    l === "art" ? "Find by tile ID" : l === "surface" ? "Find a mask or surface" : "Find a heading";
  const used = new Set<number>();
  for (let i = 0; i < d.count; i++) used.add(d.read(i, l));
  const size = l === "art" ? t.art.length : l === "cpu" ? 65 : 256;
  const ids =
    filter === "Used" ? [...used].sort((a, b) => a - b) : Array.from({ length: size }, (_, i) => i);
  tiles.classList.toggle("course", d.course);
  const fragment = document.createDocumentFragment(),
    q = query.value.toLowerCase().trim();
  let count = 0;
  for (const id of ids) {
    if (l === "cpu" && id && id > 32 !== (filter === "Coast")) continue;
    const desc = t.description(l, id);
    if (q && !(String(id).includes(q) || desc.toLowerCase().includes(q))) continue;
    const b = el("button", "tile");
    b.title = desc + " · ID " + id;
    b.setAttribute("aria-label", b.title);
    b.dataset.id = String(id);
    b.classList.toggle("chosen", board.ids[l] === id);
    b.append(thumb(l, id));
    if (l === "cpu" && !id) b.append(icon(X));
    else if (l === "surface") b.append(el("small", "", String(id)));
    b.onclick = () => pick(id, false);
    fragment.append(b);
    count++;
  }
  if (!count) fragment.append(el("p", "", "No matches"));
  $("#tileCount").textContent = String(count);
  tiles.replaceChildren(fragment);
  tiles.scrollTop = 0;
}
function pick(id: number, sampled = true) {
  if (!current || board.active) return;
  const l = board.layer;
  board.stamp = undefined;
  board.ids[l] = id;
  if (sampled) {
    query.value = "";
    filter = l === "cpu" ? (id > 32 ? "Coast" : "Drive") : "All";
    palette();
  }
  $(".chosen", tiles)?.classList.remove("chosen");
  const chosen = tileButton(id);
  chosen?.classList.add("chosen");
  if (sampled) chosen?.scrollIntoView({ block: "nearest" });
  if (["Pan", "Restore", "Pick", "Stamp", "Circuit", "Steer"].includes(board.tool))
    selectTool("Brush");
  if (board.original) compare();
  brush();
  syncTools();
  board.refresh();
  side.classList.remove("open");
}
function tileButton(id: number) {
  return tiles.querySelector<HTMLElement>('[data-id="' + id + '"]');
}
function brush() {
  if (!current) return;
  const l = board.layer,
    id = board.ids[l],
    t = board.tiles;
  const row = el("div", "row"),
    desc = el("div", "grow");
  desc.append(
    el("b", "", board.stamp ? "Stamp · " + board.stamp.length + " cells" : t.description(l, id)),
    el(
      "small",
      "",
      l === "art"
        ? t.numeric
          ? "No tileset · IDs only"
          : t.sheet
        : l === "cpu"
          ? "Direction " + id
          : "Surface " + id,
    ),
  );
  row.append(thumb(l, id), desc);
  if (!board.doc.course && l === "art") {
    const s = t.surfacePairs.get(id);
    const link = el("label", "row link"),
      input = el("input");
    input.type = "checkbox";
    input.checked = board.linked;
    input.onchange = () => {
      board.linked = input.checked;
    };
    link.title =
      "Also paint the most common original surface for each tile. Stamps copy the actual surface.";
    link.append(
      input,
      "Link surface" + (board.stamp ? "" : s === undefined ? " · No match" : " " + s),
    );
    desc.append(link);
  }
  if (l === "cpu") {
    const steer = btn(
      "Steer (T)",
      Route,
      () => {
        selectTool("Steer");
        side.classList.remove("open");
        toast("Drag along the driving line");
      },
      "Steer",
    );
    row.append(steer);
  }
  $("#brush").replaceChildren(row);
}
function open(e: Entry) {
  try {
    const t = new Tiles(e),
      d = documentFor(e);
    if (current) cameras.set(current, board.camera);
    current = e;
    modal.close();
    intro.hidden = true;
    save.disabled = false;
    side.classList.remove("open");
    document.body.classList.add("ready");
    board.open(t, d);
    $("#board").focus({ preventScroll: true });
    const camera = cameras.get(e);
    if (camera) board.camera = camera;
    $("#layers h2").textContent = d.course ? "Construction Kit" : "Layers";
    original.setAttribute("aria-pressed", "false");
    $("#mode").hidden = true;
    filter = "All";
    query.value = "";
    changed();
    layers();
    palette();
    inspect();
    tileButton(board.ids.art)?.scrollIntoView({ block: "center" });
    if (t.numeric) toast("Showing IDs · Import with the original tileset for artwork");
  } catch (err) {
    error(err);
  }
}
function createCourse(template: Entry) {
  try {
    const source = documentFor(template);
    let i = 1;
    const path = () => "CONSTRUC/COURS" + String(i).padStart(3, "0") + ".DAT";
    while (list.some((e) => e.asset.path === path())) i++;
    if (i > 999) throw Error("All course numbers are in use.");
    const d = new TrackDocument(true, source.export());
    for (let n = 0; n < 625; n++) d.paint(n, "art", 5);
    d.commit("Clear layout");
    d.changeSettings({ ...d.settings, name: "NEW COURSE " + i });
    const e = { ...template, doc: d, asset: { ...template.asset, path: path() }, imported: true };
    list.unshift(e);
    open(e);
    selectTool("Circuit");
    settings(d, changed);
  } catch (err) {
    error(err);
  }
}
const params = new URLSearchParams(location.search);
async function install(sources: Source[], local = false) {
  if (!sources.length) return;
  const trackSources = sources.filter((f) =>
    /\.(?:WRD|SHR|BIN|ISO|CUE|JNK|DAT)$|1PLMAPS\/|(?:GRFS\/[^/]+|CONBLOCK|SURFACE|PARALLAX)\.PCX$/i.test(
      f.path,
    ),
  );
  const { library: lib } = await readFiles(trackSources);
  const added = entries(lib);
  if (!added.length) {
    if (!local) throw Error("No tracks found in this folder.");
    return;
  }
  library = lib;
  list = [...added, ...list.filter((e) => e.doc || e.imported)];
  browseButton.disabled = false;
  open(
    added.find((e) => e.asset.path === params.get("path")) ??
      added.find((e) => e.asset.path === "MAPS/BEACH4.WRD") ??
      added[0],
  );
  if (!local && added.length > 1) browseButton.click();
}
async function loose(sources: Source[]) {
  if (!sources.length) return;
  const one = sources[0];
  if (!one.path.includes(".") && one.size > 131000) throw Error("Direction file is too large.");
  const added =
    current && sources.length === 1 && !one.path.includes(".")
      ? [attachCPU(current, one.path, await one.read(0, one.size))]
      : await importTracks(sources, library);
  list.unshift(...added);
  browseButton.disabled = false;
  open(added[0]);
  if (added.length > 1) browseButton.click();
}
for (const id of ["folder", "files"]) {
  const input = $<HTMLInputElement>("#" + id);
  input.onchange = () => {
    const sources = picked(input.files!);
    input.value = "";
    void (id === "folder" ? install(sources) : loose(sources)).catch(error);
  };
}
window.ondragover = (e) => {
  e.preventDefault();
  document.body.classList.add("dragging");
};
window.ondragleave = (e) => {
  if (!e.relatedTarget) document.body.classList.remove("dragging");
};
window.ondrop = (e) => {
  e.preventDefault();
  document.body.classList.remove("dragging");
  if (e.dataTransfer?.files.length) void loose(picked(e.dataTransfer.files)).catch(error);
};
window.onbeforeunload = (e) => {
  if (list.some((t) => t.doc?.unexported)) {
    e.preventDefault();
    e.returnValue = true;
  }
};
window.onblur = () => {
  board.space = false;
  board.cancel();
};
window.onkeyup = (e) => {
  if (e.code === "Space") {
    board.space = false;
    board.refresh();
  }
};
window.onkeydown = (e) => {
  if (modal.open || !current) return;
  const k = e.key.toLowerCase(),
    ctrl = e.metaKey || e.ctrlKey;
  if (e.target instanceof HTMLInputElement) {
    if (k === "escape") e.target.blur();
    return;
  }
  if (k === "escape") {
    if (board.active) board.cancel();
    else if (board.original) compare();
    else {
      selectTool("Brush");
      board.stamp = undefined;
      syncTools();
      brush();
    }
    side.classList.remove("open");
    return;
  }
  if (board.active) return;
  if (ctrl) {
    if (k === "s") save.click();
    else if (k === "z" || k === "y") historyStep(e.shiftKey || k === "y");
    else if (k === "o") openDialog();
    else return;
  } else if (e.code === "Space") {
    board.space = true;
    board.refresh();
  } else if (["1", "2", "3"].includes(k)) selectLayer(layerList[+k - 1][0]);
  else if (k === "+" || k === "=") board.zoom(1.25);
  else if (k === "-") board.zoom(0.8);
  else if (k === "f") board.fit();
  else if (k === "c" && !e.repeat) compare();
  else if (k === "d") changes.click();
  else if (k === "#") grid.click();
  else if (k === "o") browseButton.click();
  else if (k === "?") help();
  else {
    const tool = tools.find((t, i) => t[2] === k && !toolButtons[i].hidden);
    if (!tool) return;
    selectTool(tool[0]);
  }
  e.preventDefault();
};
// The tool rail and palette are intentionally compact. Expose names and
// shortcuts on hover as well as to keyboard and screen-reader users.
const tip = el("div", "tooltip");
tip.hidden = true;
document.body.append(tip);
for (const button of [
  ...toolButtons,
  ...view.querySelectorAll("button"),
  ...$("#display").querySelectorAll("button"),
]) {
  const title = button.title;
  if (!title) continue;
  button.removeAttribute("title");
  if (!button.hasAttribute("aria-label")) button.setAttribute("aria-label", title);
  const show = () => {
    const r = button.getBoundingClientRect();
    tip.textContent = title;
    tip.hidden = false;
    const left =
      button.parentElement?.id === "toolbox"
        ? r.right + 12
        : r.left + (r.width - tip.offsetWidth) / 2;
    const top =
      button.parentElement?.id === "toolbox"
        ? r.top + (r.height - tip.offsetHeight) / 2
        : r.top - tip.offsetHeight - 10;
    tip.style.left = Math.max(6, Math.min(innerWidth - tip.offsetWidth - 6, left)) + "px";
    tip.style.top = Math.max(6, top) + "px";
  };
  button.onpointerenter = (e) => {
    if (e.pointerType === "mouse") show();
  };
  button.onfocus = () => {
    if (button.matches(":focus-visible")) show();
  };
  button.onpointerleave = button.onblur = () => {
    tip.hidden = true;
  };
  button.addEventListener("pointerdown", () => {
    tip.hidden = true;
  });
}
function empty() {
  if (current) return;
  intro.replaceChildren(
    icon(MapIcon, 44),
    el("h1", "", "Open your tracks"),
    el("p", "", "Choose your MM2 folder or drop a track here. Your files stay on this device."),
    btn("Select MM2 folder", FolderOpen, () => $("#folder").click(), "Choose MM2 folder"),
    btn("Select tracks", Upload, () => $("#files").click(), "Open track files"),
  );
}
async function launch() {
  await init();
  if (params.has("viewer") && window.opener) {
    const source = window.opener;
    const receive = (e: MessageEvent) => {
      if (e.origin !== location.origin || e.source !== source || e.data?.type !== "mm2-files")
        return;
      window.removeEventListener("message", receive);
      const files = e.data.files as [string, Uint8Array][];
      void loose(files.map(([path, b]) => memorySource(path, b))).catch(error);
    };
    window.addEventListener("message", receive);
    source.postMessage("mm2-ready", location.origin);
    empty();
    return;
  }
  await install(await localFiles().catch(() => []), true);
  empty();
}
void launch().catch((err) => {
  empty();
  error(err);
});
