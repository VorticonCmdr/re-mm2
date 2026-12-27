import { zipSync, unzipSync } from "fflate";
import { catalog, stem, type Asset } from "../viewer/catalog";
import { basename, Library, readFiles, type Source } from "../viewer/files";
import { TrackDocument, validateMap } from "./model";

export type Entry = {
  asset: Asset;
  lib: Library;
  cpuPath?: string;
  doc?: TrackDocument;
  imported?: boolean;
};

export function entries(lib: Library) {
  const list: Entry[] = [];
  const paths = new Set<string>();
  // Index only maps and course headers. Leave unrelated archive members packed.
  const maps = new Library();
  for (const path of lib.keys()) {
    if (/(\.WRD|COURS\d+\.DAT|TEMP\.JNK)$/i.test(path)) maps.set(path, lib.get(path)!);
  }
  for (const a of catalog(maps, [])) {
    if ((!a.track && a.kind !== "Courses") || paths.has(a.path)) continue;
    paths.add(a.path);
    // Several game slots reference the same physical file. Keep one edit history.
    if (a.track?.number === -1 && stem(a.path) !== "GARDEN6") {
      a.track = { ...a.track, sheet: "", collision: "" };
    }
    const expected = a.track?.directions || "MAPS/1PLMAPS/" + stem(a.path);
    const cpuPath = a.track && lib.has(expected) ? expected : undefined;
    list.push({ asset: a, lib, cpuPath });
  }
  return list;
}
export function documentFor(e: Entry) {
  return (e.doc ??= new TrackDocument(
    !e.asset.track,
    e.lib.get(e.asset.path)!,
    e.cpuPath ? e.lib.get(e.cpuPath) : undefined,
  ));
}

export function pairedZip(e: Entry) {
  const d = documentFor(e);
  if (!e.cpuPath || !d.hasCPU) throw Error("Missing CPU map.");
  return zipSync({ [e.asset.path]: d.export(), [e.cpuPath]: d.export("cpu") }, { level: 0 });
}

const assetName =
  /^(?:[A-Z0-9_ -]+\.WRD|COURS\d{3}\.DAT|TEMP\.JNK|COLLIS[123]\.DAT|[A-Z0-9_ -]+\.PCX|[A-Z0-9_ -]{1,16})$/i;
export function memorySource(path: string, bytes: Uint8Array): Source {
  return { path, size: bytes.length, read: async (start, end) => bytes.slice(start, end) };
}
export function fromZip(bytes: Uint8Array) {
  let total = 0;
  const unpacked = unzipSync(bytes, {
    filter: (file) => {
      if (
        !/^(?:MAPS\/)?(?:[\w -]+\.WRD|1PLMAPS\/[\w -]+)$|^(?:(?:CONSTRUC|MM2CDAT)\/)?(?:COURS\d{3}\.DAT|TEMP\.JNK)$/i.test(
          file.name,
        )
      )
        return false;
      total += file.originalSize;
      if (file.originalSize > 1_000_000 || total > 16_000_000)
        throw Error("Too much track data in ZIP.");
      return true;
    },
  });
  return Object.entries(unpacked).map(([name, b]) => memorySource(name, b));
}

// File pickers omit directories. Restore the DOS subdirectories for loose files.
// A supplied map always takes precedence over any installed copy.
export async function importTracks(files: Source[], base?: Library) {
  const normalized: Source[] = [];
  for (const f of files) {
    if (/\.zip$/i.test(f.path)) {
      if (f.size > 32_000_000) throw Error("Select a track ZIP under 32 MB.");
      normalized.push(...fromZip(await f.read(0, f.size)));
      continue;
    }
    let path = f.path.toUpperCase();
    if (!path.includes("/")) {
      if (!assetName.test(path)) throw Error("Choose a WRD, COURSxxx.DAT, TEMP.JNK or track ZIP.");
      if (!path.includes(".")) path = "MAPS/1PLMAPS/" + path;
      if (path.endsWith(".PCX"))
        path = (/^(CONBLOCK|SURFACE|PARALLAX)\./.test(path) ? "PRESENT/" : "GRFS/") + path;
      if (/^COURS\d{3}\.DAT$|^TEMP\.JNK$/.test(path)) path = "CONSTRUC/" + path;
    }
    normalized.push({ ...f, path });
  }
  const { library } = await readFiles(normalized);
  // Only borrow rendering resources and compatible sidecars, never other tracks.
  const paths = [...library.keys()];

  const list = entries(library);
  if (!list.length)
    throw Error(
      "No track found. Include a WRD with its optional direction file, or a COURSxxx.DAT file.",
    );
  const companions = paths.filter((path) => path.startsWith("MAPS/1PLMAPS/"));
  const sheets = paths.filter((path) => path.startsWith("GRFS/"));
  const masks = paths.filter((path) => /^DATA\/COLLIS[123]\.DAT$/.test(path));
  for (const e of list) {
    e.imported = true;
    const t = e.asset.track;
    if (t) {
      if (!t.sheet && sheets.length === 1) t.sheet = sheets[0];
      if (!t.collision && masks.length === 1) t.collision = masks[0];
      if (!e.cpuPath && list.length === 1 && companions.length === 1 && !t.directions)
        e.cpuPath = companions[0];
      if (!e.cpuPath && base) {
        const path = t.directions || "MAPS/1PLMAPS/" + stem(e.asset.path);
        const cpu = base.get(path),
          b = library.get(e.asset.path)!;
        if (cpu && b[1] === cpu[1] && b[3] === cpu[3]) {
          library.set(path, cpu);
          e.cpuPath = path;
        }
      }
    }
    if (base)
      for (const path of t
        ? [t.sheet, t.collision]
        : ["PRESENT/CONBLOCK.PCX", "PRESENT/SURFACE.PCX", "PRESENT/PARALLAX.PCX"]) {
        if (path && !library.has(path) && base.has(path)) library.set(path, base.get(path)!);
      }
    documentFor(e);
  }
  for (const p of companions)
    if (!list.some((e) => e.cpuPath === p))
      throw Error("No matching track for " + basename(p) + ". Include its original WRD.");
  return list;
}

export function attachCPU(e: Entry, name: string, bytes: Uint8Array) {
  const d = documentFor(e);
  const { w, h } = validateMap(bytes, true);
  if (d.course || d.w !== w || d.h !== h)
    throw Error("Choose a CPU file with matching dimensions.");
  if (!/^[A-Z0-9_-]{1,16}$/i.test(name)) throw Error("Choose an extensionless 1PLMAPS file.");
  const expected = e.asset.track!.directions;
  if (expected && basename(expected) !== name.toUpperCase())
    throw Error("This track expects " + basename(expected) + ".");
  // Return a new entry so the current tab's other histories remain intact.
  return {
    ...e,
    doc: new TrackDocument(false, d.export(), bytes),
    cpuPath: "MAPS/1PLMAPS/" + name.toUpperCase(),
    imported: true,
  };
}
