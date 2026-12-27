import init from "../../wasm/mm2_web";
import {
  Boxes,
  Star,
  History,
  Image,
  Gamepad2,
  FlagTriangleRight,
  TrafficCone,
  AudioLines,
  Music2,
  Film,
  Database,
  Search,
  FolderOpen,
  Keyboard,
  LayoutGrid,
  List,
  ArrowUpDown,
  ChevronDown,
  ArrowUpRight,
  Menu,
  X,
  Disc3,
  File,
  FileText,
  FolderSearch,
  FileAudio,
  FileArchive,
  FolderPlus,
  HardDrive,
  Check,
  Play,
  Square,
} from "lucide";
import { readFiles, localFiles, picked, Library, type Source } from "./files";
import { catalog, types, type Asset, sizeText, fileName } from "./catalog";
import { picture, logo } from "./render";
import { preview } from "./detail";
import { sampleThumb, listen } from "./audio";
import { $, el, btn, icon } from "./ui";
import "./style.css";

const nav = $("nav"),
  gallery = $("#gallery"),
  scroll = $("#scroll"),
  notice = $("#notice"),
  search = $<HTMLInputElement>("#search input");
const sort = $<HTMLSelectElement>("#sort select"),
  folder = $<HTMLInputElement>("#folder"),
  files = $<HTMLInputElement>("#files");
const headings = ["All assets", "Favorites", "Recent", ...types];
const shapes = [
  Boxes,
  Star,
  History,
  Image,
  Gamepad2,
  FlagTriangleRight,
  TrafficCone,
  AudioLines,
  Music2,
  Film,
  Database,
];
let lib = new Library(),
  assets: Asset[] = [],
  visible: Asset[] = [],
  section = "Graphics",
  filter = "",
  list = false;
try {
  list = localStorage.mm2View === "list";
} catch {
  /* Keep the default grid. */
}
function readIds(key: string): string[] {
  try {
    const ids = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(ids) ? ids.filter((id) => typeof id === "string") : [];
  } catch {
    return [];
  }
}
function remember(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* Private browsing may disable persistence. */
  }
}
const stars = new Set(readIds("mm2Stars"));
let recent = readIds("mm2Recent");
const query = () => search.value.trim().toLowerCase();
const includes = (a: Asset) =>
  query()
    .split(/\s+/)
    .every((t) =>
      [a.name, a.path, a.group, a.kind, a.chunk?.name, a.chunk?.tag, a.track?.sheet]
        .join(" ")
        .toLowerCase()
        .includes(t),
    );
function selected(s: string) {
  if (s === "Recent") return recent.flatMap((id) => assets.find((a) => a.id === id) ?? []);
  return assets.filter(
    (a) => s === "All assets" || a.kind === s || (s === "Favorites" && stars.has(a.id)),
  );
}
function navigation() {
  nav.replaceChildren();
  headings.forEach((s, i) => {
    if (i === 0 || i === 3) nav.append(el("h3", "", i === 0 ? "Library" : "Asset types"));
    const button = btn(
      s,
      shapes[i],
      () => {
        section = s;
        filter = "";
        search.value = "";
        document.body.classList.remove("drawer");
        draw();
      },
      s,
    );
    button.append(el("span", "", String(selected(s).length)));
    button.setAttribute("aria-current", String(!query() && s === section));
    nav.append(button);
  });
}
function favorite(a: Asset) {
  const button = btn("Favorite", Star, () => {
    stars.has(a.id) ? stars.delete(a.id) : stars.add(a.id);
    remember("mm2Stars", JSON.stringify([...stars]));
    update();
    navigation();
    if (!$<HTMLDialogElement>("#detail").open && section === "Favorites") draw(false);
  });
  function update() {
    button.className = "favorite";
    button.title = stars.has(a.id) ? "Remove from favorites" : "Add to favorites";
    button.setAttribute("aria-label", button.title + " · " + a.name);
    button.setAttribute("aria-pressed", String(stars.has(a.id)));
  }
  update();
  return button;
}
function fallback(a: Asset) {
  return icon(
    a.cd
      ? Disc3
      : a.kind === "Music"
        ? Music2
        : a.kind === "Sound effects"
          ? AudioLines
          : a.group === "Text"
            ? FileText
            : a.group === "Archives"
              ? FileArchive
              : a.group === "Audio banks"
                ? FileAudio
                : File,
    42,
  );
}
const pending = new WeakMap<Element, Asset>();
const thumbs = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const target = entry.target,
        a = pending.get(target);
      if (!a) continue;
      thumbs.unobserve(target);
      void thumbnail(a, target);
    }
  },
  { root: scroll, rootMargin: "180px" },
);
async function thumbnail(a: Asset, target: Element) {
  try {
    if (a.cd) {
      const disc = el("span", "disc", String(a.cd.number).padStart(2, "0"));
      target.replaceChildren(disc);
      return;
    }
    if (
      (a.kind === "Sound effects" && !a.chunk) ||
      (a.kind === "Data files" && !["Directions", "Surfaces"].includes(a.group))
    ) {
      target.replaceChildren(fallback(a));
      return;
    }
    if (a.chunk?.tag === "SONG") {
      // Yield between long tracker mixes, especially in the debug wasm build.
      await new Promise((resolve) => setTimeout(resolve, 0));
      if (!target.isConnected) return;
    }
    const c = a.chunk ? sampleThumb(a, lib.get(a.path)!) : await picture(a, lib, "Artwork", true);
    if (!target.isConnected) return;
    const thumb = el("canvas");
    const scale = Math.min(1, 520 / c.width, 420 / c.height);
    thumb.width = Math.round(c.width * scale);
    thumb.height = Math.round(c.height * scale);
    thumb.getContext("2d")!.drawImage(c, 0, 0, thumb.width, thumb.height);
    target.replaceChildren(thumb);
  } catch {
    target.replaceChildren(fallback(a));
  }
}
let audition: AbortController | undefined;
function playButton(a: Asset) {
  const button = btn("Play " + a.name, Play, async () => {
    const stopping = button.getAttribute("aria-pressed") === "true";
    audition?.abort();
    if (stopping) return;
    const controller = (audition = new AbortController());
    const update = (playing: boolean) => {
      button.setAttribute("aria-pressed", String(playing));
      button.replaceChildren(icon(playing ? Square : Play, 15));
      button.title = (playing ? "Stop " : "Play ") + a.name;
      button.setAttribute("aria-label", button.title);
    };
    update(true);
    controller.signal.onabort = () => update(false);
    try {
      await listen(a, lib.get(a.path)!, controller.signal, () => controller.abort());
    } catch {
      if (controller.signal.aborted) return;
      controller.abort();
      select(a);
    }
  });
  button.className = "listen";
  return button;
}
function select(a: Asset) {
  audition?.abort();
  preview(
    lib,
    assets,
    visible,
    a,
    favorite,
    () => {
      const focusIndex = visible.indexOf(a);
      draw(false);
      gallery
        .querySelectorAll<HTMLButtonElement>(".card")
        [focusIndex]?.focus({ preventScroll: true });
    },
    (item) => {
      recent = [item.id, ...recent.filter((id) => id !== item.id)].slice(0, 50);
      remember("mm2Recent", JSON.stringify(recent));
    },
  );
}
function draw(reset = true) {
  audition?.abort();
  navigation();
  const base = query() ? assets.filter(includes) : selected(section);
  const grouping = !!query() || headings.indexOf(section) < 3;
  const group = (a: Asset) => (grouping ? a.kind : a.group);
  const groups = [...new Set(base.map(group))];
  if (!groups.includes(filter)) filter = "";
  visible = base.filter((a) => !filter || group(a) === filter);
  if (sort.value !== "default")
    visible.sort((a, b) =>
      sort.value === "size"
        ? b.size - a.size
        : (sort.value === "name" ? a.name : fileName(a)).localeCompare(
            sort.value === "name" ? b.name : fileName(b),
            "en",
            { numeric: true },
          ),
    );
  $("#toolbar").hidden = !assets.length;
  $("h1").textContent = query() ? "Search results" : section;
  $("#count").textContent = visible.length + " asset" + (visible.length === 1 ? "" : "s");
  const filters = $("#filters");
  filters.replaceChildren();
  if (groups.length > 1)
    for (const g of ["", ...groups]) {
      const b = el("button", "chip", g || "All");
      b.setAttribute("aria-pressed", String(g === filter));
      b.onclick = () => {
        filter = g;
        draw();
      };
      filters.append(b);
    }
  $("#list").setAttribute("aria-pressed", String(list));
  $("#grid").setAttribute("aria-pressed", String(!list));
  gallery.classList.toggle("list", list);
  if (reset) scroll.scrollTop = 0;
  thumbs.disconnect();
  const entries = document.createDocumentFragment();
  for (const a of visible) {
    const card = el("article"),
      open = el("button", "card"),
      art = el("div", "art"),
      label = el("div", "label");
    art.dataset.kind = a.kind;
    art.dataset.group = a.group;
    const filename = a.cd
      ? "CD-DA · Stereo"
      : a.track && a.track.number >= 0
        ? "#" + String(a.track.number).padStart(2, "0") + " · " + fileName(a)
        : fileName(a);
    label.append(el("strong", "", a.name), el("code", "", filename));
    open.append(art, label, el("span", "type", a.kind), el("code", "bytes", sizeText(a.size)));
    open.onclick = () => select(a);
    open.title = a.path;
    card.append(open, favorite(a));
    if (a.kind === "Sound effects" || a.kind === "Music") card.append(playButton(a));
    entries.append(card);
    pending.set(art, a);
    thumbs.observe(art);
  }
  gallery.replaceChildren(entries);
  notice.hidden = !!visible.length;
  if (!visible.length) {
    const msg = query()
      ? "Try another name, file extension or folder."
      : section === "Favorites"
        ? "Star an asset to keep it here."
        : section === "Recent"
          ? "Open an asset to see it here."
          : "Open a folder containing these files.";
    notice.replaceChildren(
      icon(FolderSearch, 38),
      el("h2", "", query() ? "No matches" : "Nothing here yet"),
      el("p", "muted", msg),
    );
  }
}
function empty(
  message = "Choose your MM2 installation or the game folder containing it and the CD image.",
) {
  document.body.classList.add("empty");
  notice.hidden = false;
  const choose = btn("Open game folder", FolderOpen, () => folder.click(), "Open folder");
  choose.className = "primary";
  const single = btn("Select files", FolderPlus, () => files.click(), "Select files");
  notice.replaceChildren(
    icon(Boxes, 48),
    el("h1", "", "Micro Machines 2"),
    el("p", "muted", message),
    choose,
    single,
    el("small", "", "Decoded in this tab. Your files stay on this device."),
  );
}
let loadId = 0;
const brand = $("#brand");
async function load(sources: Source[]) {
  const id = ++loadId;
  audition?.abort();
  if (!sources.length) {
    empty();
    return;
  }
  document.body.classList.remove("empty");
  $("#toolbar").hidden = true;
  thumbs.disconnect();
  gallery.replaceChildren();
  nav.replaceChildren();
  assets = [];
  visible = [];
  lib = new Library();
  search.value = "";
  $("footer .source")?.remove();
  $("footer .warning")?.remove();
  document.body.classList.remove("drawer");
  notice.hidden = false;
  notice.textContent = "Reading original files…";
  try {
    const { library, audio, warnings } = await readFiles(sources);
    if (id !== loadId) return;
    lib = library;
    assets = catalog(lib, audio);
    brand.firstElementChild!.replaceWith(el("strong", "", "MM2"));
    const badge = lib.get("PRESENT/CARGRP2.PCX");
    if (badge)
      try {
        brand.firstElementChild!.replaceWith(logo(badge));
      } catch {
        warnings.push("Invalid logo PCX.");
      }
    const status = el("div", "source"),
      meta = el("div");
    meta.append(
      el("strong", "", audio.length ? "MM2 + CD" : "Local files"),
      el("small", "", assets.length + " assets"),
    );
    status.append(icon(HardDrive, 19), meta, icon(Check, 15));
    $("footer").prepend(status);
    if (warnings.length) $("footer").prepend(el("small", "warning", warnings.join(" ")));
    search.value = "";
    filter = "";
    section = assets.some((a) => a.kind === "Graphics") ? "Graphics" : "All assets";
    if (assets.length) draw();
    else empty("No supported files found. Choose the MM2 folder or its parent.");
  } catch (e) {
    if (id === loadId) empty("Could not read the library. " + String(e));
  }
}
function help() {
  const dialog = $<HTMLDialogElement>("#help");
  dialog.replaceChildren(
    btn("Close", X, () => dialog.close()),
    el("h2", "", "Keyboard shortcuts"),
  );
  for (const [key, what] of [
    ["/", "Search all assets"],
    ["← →", "Previous / next asset"],
    ["Space", "Play or pause"],
    ["Esc", "Close preview or clear search"],
    ["?", "Show shortcuts"],
  ]) {
    const row = el("div", "row", what);
    row.append(el("kbd", "", key));
    dialog.append(row);
  }
  dialog.showModal();
}
$("#keys").append(icon(Keyboard, 21));
$("#keys").onclick = help;
$("#menu").append(icon(Menu));
$("#menu").onclick = () => document.body.classList.toggle("drawer");
$("#shade").onclick = () => document.body.classList.remove("drawer");
$("#open").prepend(icon(FolderOpen));
$("#open").onclick = () => folder.click();
$("#search").prepend(icon(Search, 19));
$("#sort").prepend(icon(ArrowUpDown, 16));
$("#sort").append(icon(ChevronDown, 14));
$("#game").prepend(icon(Gamepad2));
$("#game").append(icon(ArrowUpRight, 16));
for (const [id, shape] of [
  ["grid", LayoutGrid],
  ["list", List],
] as const) {
  $("#" + id).append(icon(shape));
  $("#" + id).onclick = () => {
    list = id === "list";
    remember("mm2View", id);
    draw();
  };
}
sort.onchange = () => draw();
search.oninput = () => {
  if (assets.length) {
    filter = "";
    draw();
  }
};
document.addEventListener("keydown", (e) => {
  if (document.querySelector("dialog[open]")) return;
  if (e.key === "Escape") {
    audition?.abort();
    document.body.classList.remove("drawer");
    if (search.value) {
      search.value = "";
      filter = "";
      if (assets.length) draw();
    }
    search.blur();
    return;
  }
  if (e.target === search) {
    if (e.key === "Enter" && visible.length) select(visible[0]);
    return;
  }
  if (e.key === "/") {
    e.preventDefault();
    search.focus();
  }
  if (e.key === "?") help();
});
async function start() {
  await init();
  for (const input of [folder, files])
    input.onchange = () => {
      if (input.files?.length) void load(picked(input.files));
      input.value = "";
    };
  const sources = await localFiles().catch(() => []);
  if (!loadId) await load(sources);
}
start().catch((e) => {
  notice.textContent = "Could not load the game decoders. " + String(e);
});
