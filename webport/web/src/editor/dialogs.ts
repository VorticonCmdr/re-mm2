import {
  X,
  Check,
  FileArchive,
  Download,
  RotateCcw,
  FolderOpen,
  FilePlus2,
  Search,
  Upload,
  TriangleAlert,
  Flag,
  CircleCheck,
} from "lucide";
import { $, el, btn, icon, download } from "../viewer/ui";
import { basename, Library } from "../viewer/files";
import { picture } from "../viewer/render";
import { type Entry, documentFor, pairedZip } from "./library";
import type { CourseSettings, TrackDocument } from "./model";

export const modal = $<HTMLDialogElement>("#modal");
let observer: IntersectionObserver | undefined;
modal.onclose = () => observer?.disconnect();
modal.onclick = (e) => {
  if (e.target === modal) modal.close();
};
export function dialog(title: string, wide = false) {
  observer?.disconnect();
  const body = el("div", "body"),
    head = el("div", "row");
  head.append(
    el("h1", "grow", title),
    btn("Close", X, () => modal.close()),
  );
  body.append(head);
  modal.replaceChildren(body);
  modal.classList.toggle("wide", wide);
  if (!modal.open) modal.showModal();
  return body;
}
export function error(e: unknown) {
  dialog("Couldn’t open track").append(el("p", "", String(e instanceof Error ? e.message : e)));
}
export function nameOf(e: Entry) {
  return e.doc?.course ? e.doc.settings.name || basename(e.asset.path) : e.asset.name;
}
export function routeText(d: TrackDocument) {
  const n = d.route;
  return n > 0
    ? n + " blocks · Valid loop"
    : [
        "Place a start block",
        "Route leaves the grid",
        "Connect the loop",
        "",
        "Too short · 30 blocks minimum",
        "Too long · 174 blocks maximum",
        "Missing vehicle graphics",
      ][-n];
}
export function browse(
  list: Entry[],
  current: Entry | undefined,
  open: (e: Entry) => void,
  create: (e: Entry) => void,
) {
  const box = dialog("Choose a track", true);
  const bar = el("div", "row search"),
    input = el("input"),
    filters = el("div", "row filters"),
    grid = el("div", "gallery");
  input.type = "search";
  input.placeholder = "Search tracks or filenames";
  input.setAttribute("aria-label", input.placeholder);
  bar.append(icon(Search), input);
  const template = current && !current.asset.track ? current : list.find((e) => !e.asset.track);
  if (template)
    bar.append(
      btn("New course from " + nameOf(template), FilePlus2, () => create(template), "New course"),
    );
  box.append(bar, filters, grid);
  let group = 0;
  const sets = [
    list,
    list.filter((e) => e.asset.track),
    list.filter((e) => !e.asset.track),
    list.filter((e) => e.imported),
    list.filter((e) => e.doc?.unexported),
  ];
  const render = () => {
    observer?.disconnect();
    grid.replaceChildren();
    grid.scrollTop = 0;
    for (const [i, b] of [...filters.children].entries())
      b.classList.toggle("selected", group === i);
    const matches = sets[group].filter((e) =>
      (nameOf(e) + " " + e.asset.path).toLowerCase().includes(input.value.toLowerCase().trim()),
    );
    const cards = new Map<Element, Entry>();
    observer = new IntersectionObserver(
      (rows) => {
        for (const row of rows)
          if (row.isIntersecting) {
            observer?.unobserve(row.target);
            const e = cards.get(row.target)!;
            const thumb = $(".thumb", row.target);
            // Render changes from working bytes while leaving the source library untouched.
            let lib = e.lib;
            if (e.doc?.changed("map")) {
              lib = new Library();
              for (const path of e.asset.track
                ? [e.asset.track.sheet]
                : ["PRESENT/CONBLOCK.PCX", "PRESENT/SURFACE.PCX", "PRESENT/PARALLAX.PCX"]) {
                if (e.lib.has(path)) lib.set(path, e.lib.get(path)!);
              }
              lib.set(e.asset.path, e.doc.export());
            }
            void picture(e.asset, lib, "Artwork", true)
              .then((c) => thumb.replaceChildren(c))
              .catch(() => {
                thumb.textContent = "Tile IDs";
              });
          }
      },
      { root: grid, rootMargin: "60px" },
    );
    for (const e of matches) {
      const b = el("button", "card"),
        thumb = el("div", "thumb");
      thumb.append(icon(Flag, 26));
      b.append(
        thumb,
        el("b", "", nameOf(e)),
        el(
          "small",
          "",
          basename(e.asset.path) +
            (e.asset.group === "CD" ? " · CD" : "") +
            (e.doc?.unexported ? " • Edited" : e.imported ? " • Import" : ""),
        ),
      );
      b.classList.toggle("selected", current === e);
      b.title = e.asset.path;
      b.onclick = () => open(e);
      grid.append(b);
      cards.set(b, e);
      observer.observe(b);
    }
    if (!matches.length) grid.append(el("p", "", "No matching tracks."));
  };
  ["All", "Built-in", "Construction Kit", "Imports", "Unsaved"].forEach((label, i) => {
    const b = el("button", "", label + " " + sets[i].length);
    b.onclick = () => {
      group = i;
      render();
    };
    filters.append(b);
  });
  input.oninput = render;
  input.onkeydown = (e) => {
    if (e.key === "Enter") grid.querySelector("button")?.click();
  };
  render();
  input.focus();
}
export function openDialog() {
  const box = dialog("Import originals");
  box.append(
    el(
      "p",
      "",
      "Select your MM2 game folder for artwork, collision masks and CPU paths. Files stay in this browser session.",
    ),
    btn("Choose game folder", FolderOpen, () => $("#folder").click(), "Choose game folder"),
    el(
      "p",
      "",
      "Or drop files on the canvas. Choose a WRD with its optional 1PLMAPS file, a paired ZIP, or a COURSxxx.DAT file. Without a matching tileset, the editor shows tile IDs.",
    ),
    btn("Choose track files", Upload, () => $("#files").click(), "Choose track files"),
  );
}
export function settings(d: TrackDocument, changed: () => void) {
  const box = dialog("Course settings"),
    s = d.settings;
  const form = el("form"),
    warning = el("p", "warn");
  function field(key: keyof CourseSettings, label: string, min = 0, max = 9) {
    const row = el("label", "row field", label),
      input = el("input");
    input.type = key === "name" ? "text" : "number";
    input.required = true;
    if (key === "name") input.maxLength = 16;
    else {
      input.min = String(min);
      input.max = String(max);
    }
    input.value = String(s[key]);
    row.append(input);
    form.append(row);
    return input;
  }
  const name = field("name", "Name"),
    speed = field("speed", "Speed (mph)", 50, 200),
    acceleration = field("acceleration", "Acceleration", 1),
    grip = field("grip", "Grip", 1);
  const label = el("label", "row field", "Weather"),
    weather = el("select");
  ["Normal", "Icy", "Windy", "Stormy"].forEach((w, i) => weather.add(new Option(w, String(i))));
  weather.value = String(s.weather);
  label.append(weather);
  form.append(label);
  const apply = el("button", "primary", "Apply settings");
  apply.prepend(icon(Check));
  form.append(warning, apply);
  form.onsubmit = (e) => {
    e.preventDefault();
    try {
      d.changeSettings({
        name: name.value.toUpperCase().trim(),
        weather: +weather.value,
        grip: +grip.value,
        acceleration: +acceleration.value,
        speed: +speed.value,
      });
      modal.close();
      changed();
    } catch (err) {
      warning.textContent = String(err);
    }
  };
  box.append(form);
  name.focus();
}
export function exportDialog(e: Entry, changed: () => void, toast: (s: string) => void) {
  const d = documentFor(e),
    box = dialog("Export track");
  const message = el(
    "p",
    "",
    d.course
      ? "Course artwork and vehicle data stay in the original DAT."
      : "The WRD contains artwork and surfaces. CPU directions use a separate file. Start coordinates and scripted events live outside the map.",
  );
  box.append(message);
  if (d.course && d.route <= 0)
    box.append(
      el("p", "warn", "Unplayable course · " + routeText(d) + ". You can still export this draft."),
    );
  const done = () => {
    changed();
    toast("Download requested");
  };
  for (const part of d.parts) {
    const path = part === "map" ? e.asset.path : e.cpuPath!,
      n = d.changed(part),
      length = d.export(part).length;
    const desc = el("div", "grow"),
      row = el("div", "row export");
    desc.append(
      el("b", "", path),
      el(
        "small",
        "",
        length.toLocaleString("en") + " bytes · " + (n ? n + " changed" : "Byte-identical"),
      ),
    );
    row.append(
      icon(n ? TriangleAlert : CircleCheck),
      desc,
      btn(
        "Download " + basename(path),
        Download,
        () => {
          download(basename(path), new Blob([d.export(part)]));
          d.markExported(part);
          done();
        },
        "Save",
      ),
    );
    box.append(row);
  }
  if (d.hasCPU) {
    const both = btn(
      "Download both files",
      FileArchive,
      () => {
        download(
          basename(e.asset.path).replace(/\.WRD$/i, "") + ".zip",
          new Blob([pairedZip(e).slice()], { type: "application/zip" }),
        );
        for (const part of d.parts) d.markExported(part);
        modal.close();
        done();
      },
      "Download both as ZIP",
    );
    both.className = "primary";
    box.append(both);
  }
  if (d.parts.some((p) => d.changed(p)))
    box.append(
      btn(
        "Restore all original bytes",
        RotateCcw,
        () => {
          d.reset();
          modal.close();
          changed();
          toast("Restored original · Undo available");
        },
        "Restore original",
      ),
    );
}
export function help() {
  const box = dialog("Keyboard shortcuts");
  for (const [keys, action] of [
    ["B   I   G", "Brush, pick, flood fill"],
    ["L   R   S", "Line, rectangle, copy stamp"],
    ["E   Esc", "Restore cells, cancel or clear stamp"],
    ["T", "Draw a course loop or steer CPU cars"],
    ["1   2   3", "Artwork, surfaces, CPU directions"],
    ["Right click", "Pick a tile from the map"],
    ["Space + drag", "Pan · also middle drag or H"],
    ["+   −   F", "Zoom in, out, fit track"],
    ["C   D   #", "Original, highlight edits, grid"],
    ["O   Ctrl S", "Browse, export"],
    ["Ctrl Z   Ctrl Y", "Undo, redo"],
  ]) {
    const row = el("div", "row field", action);
    row.append(el("kbd", "", keys));
    box.append(row);
  }
  box.append(
    el(
      "p",
      "",
      "On Mac, use ⌘ in place of Ctrl. Scroll or pinch to zoom. Drag the minimap to travel across the track.",
    ),
  );
}
