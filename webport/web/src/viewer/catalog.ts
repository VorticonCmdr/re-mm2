import { viewer_tracks } from "../../wasm/mm2_web";
import { ascii, basename, dword, word, type Library, type AudioTrack } from "./files";

export const types = [
  "Graphics",
  "Sprites",
  "Tracks",
  "Courses",
  "Sound effects",
  "Music",
  "Videos",
  "Data files",
] as const;
export type Kind = (typeof types)[number];
export type Track = {
  number: number;
  sheet: string;
  collision: string;
  directions: string;
  x: number;
  y: number;
};
export type Asset = {
  period?: number;
  id: string;
  path: string;
  name: string;
  kind: Kind;
  group: string;
  size: number;
  track?: Track;
  cd?: AudioTrack;
  chunk?: { index: number; offset: number; tag: string; name: string };
};
export const title = (s: string) =>
  s
    .toLowerCase()
    .replace(/\b[a-z]/g, (c) => c.toUpperCase())
    .replace("Atv", "ATV");
export const fileName = (a: Asset) => basename(a.path);
export const sizeText = (n: number) =>
  n < 1024
    ? n + " B"
    : n < 1048576
      ? (n / 1024).toFixed(1) + " KB"
      : (n / 1048576).toFixed(1) + " MB";
export const stem = (s: string) => basename(s).split(".")[0];
export const vehicles: Record<string, string> = {
  PORSCHE: "Sports Car",
  MONSTERT: "Monster Truck",
  BOATPIC: "Speedboat",
  JEEPPIC: "Jeep",
  BUGGYPIC: "Beach Buggy",
  HELICOPT: "Helicopter",
  INDYPIC: "Formula 1",
  RALLYPIC: "Rally Car",
  DUMPTRUC: "Dump Truck",
  CONVERTP: "Convertible",
  ATVPIC: "ATV",
  VW: "Beetle",
  "4X4": "4×4",
  DRAGSTER: "Dragster",
  HOVERCRA: "Hovercraft",
  LEMANS: "Le Mans",
  BONUSMON: "Bonus Truck",
};
const sprites: Record<string, string> = {
  PORSCHEF: "PORSCHE",
  MONSTERF: "MONSTERT",
  BOATFRAM: "BOATPIC",
  JEEPFRAM: "JEEPPIC",
  BUGGYFRA: "BUGGYPIC",
  COPTERFR: "HELICOPT",
  INDYFRAM: "INDYPIC",
  RALLYFRA: "RALLYPIC",
  DUMPERFR: "DUMPTRUC",
  CONVERTF: "CONVERTP",
  ATVFRAME: "ATVPIC",
  BEETLEFR: "VW",
  "4WDFRAME": "4X4",
  DRAGSTER: "DRAGSTER",
  HOVERFRA: "HOVERCRA",
  LEMANSFR: "LEMANS",
  MINILEMA: "LEMANS",
};
const songs: Record<string, string> = {
  mm2title: "Title Theme",
  getready: "Get Ready",
  getreadylittle: "Get Ready (Short)",
  ditty: "Results",
  gameover: "Game Over",
  lostlife: "Lost Life",
  winner: "Winner",
  wingame: "Victory",
  bonuslevel: "Bonus Level",
  playoff: "Playoff",
};
const sheets: Record<string, string> = {
  BATHROOM: "Bathroom",
  BEACHBLO: "Beach",
  CELLARBL: "Cellar",
  DECORATE: "Decorating",
  DININGBL: "Dining Table",
  GARAGEBL: "Garage",
  GARDENBL: "Garden",
  KITCHENB: "Kitchen",
  MINIGARA: "Mini Garage",
  MINIPOOL: "Mini Pool",
  MUSICROO: "Music Room",
  PINBALLB: "Pinball",
  POOLTABL: "Pool Table",
  RAPIDBLO: "Rapids",
  TREEHOUS: "Treehouse",
  WORKSHOP: "Workshop",
};
const film: Record<string, string> = {
  SSLOGO: "Supersonic Software",
  CM: "Codemasters",
  SCC: "SCi · SCC",
  SCI: "SCi · SCI",
  SCG: "SCi · SCG",
};
export function catalog(lib: Library, cd: AudioTrack[]) {
  const assets: Asset[] = [];
  // The bank has no sample rates. Use the first matching call-site period
  // from the original release's data segment (docs/executable.md, sound.md).
  const executable = lib.get("_MM2_.EXE");
  function period(file: string, index: number) {
    if (!executable || executable.length !== 605988 || ascii(executable, 0x2a50, 2) !== "LE")
      return;
    const large = file === "MM2BIG.SFX";
    if (!large && file !== "MM2.SFX" && file !== "TITLE.SFX") return;
    for (let id = 0; id < (large ? 0x148 : 0xb9); id++) {
      if (file === "TITLE.SFX" && id !== 0x87 && id !== 0x88) continue;
      const p = 0x11200 + (large ? 0x77622 : 0x771cc) + id * 6;
      if (word(executable, p + 2) === index + 1 && word(executable, p + 4))
        return word(executable, p + 4);
    }
  }
  const add = (path: string, kind: Kind, group: string, name: string, extra: Partial<Asset> = {}) =>
    assets.push({
      id: path,
      path,
      kind,
      group,
      name: name || basename(path),
      size: lib.sizeOf(path),
      ...extra,
    });
  for (const row of viewer_tracks().split("\n")) {
    const [num, label, path, sheet, collision, directions, x, y] = row.split("\t");
    if (lib.has(path))
      add(path, "Tracks", +num >= 55 ? "Bonus" : "Race tracks", title(label), {
        track: { number: +num, sheet, collision, directions, x: +x, y: +y },
        id: path + "#" + num,
      });
  }
  for (const path of [...lib.keys()].sort((a, b) => a.localeCompare(b, "en", { numeric: true }))) {
    const s = stem(path),
      ext = path.split(".").pop()!;
    if (ext === "WRD") {
      if (!assets.some((a) => a.path === path))
        add(path, "Tracks", "Unused", title(s), {
          track: {
            number: -1,
            sheet: "GRFS/GARDENBL.PCX",
            collision: "DATA/COLLIS1.DAT",
            directions: "MAPS/1PLMAPS/" + s,
            x: 800,
            y: 800,
          },
        });
    } else if (ext === "PCX") {
      if (path.startsWith("SPRITES/"))
        add(
          path,
          "Sprites",
          sprites[s] ? "Vehicles" : "Objects",
          s === "MINILEMA" ? "Mini Le Mans" : vehicles[sprites[s]] || title(s),
        );
      else if (path.startsWith("GRFS/")) add(path, "Graphics", "Tilesets", sheets[s] || title(s));
      else if (vehicles[s]) add(path, "Graphics", "Vehicles", vehicles[s]);
      else if (/FACE|DRIVER|MOUNTED/.test(s))
        add(path, "Graphics", "Drivers", title(s.replace(/^FACES/, "Driver ")));
      else add(path, "Graphics", "Menus & UI", title(s));
    } else if (ext === "BMP") add(path, "Graphics", "Wallpapers", title(s.replace(/^MM[BS]/, "")));
    else if (/^(COURS\d+\.DAT|TEMP\.JNK)$/.test(basename(path)))
      add(
        path,
        "Courses",
        path.startsWith("MM2CDAT/") ? "CD" : "Local",
        title(ascii(lib.get(path)!, 0, 16)),
      );
    else if (ext === "FMV" || (ext === "ZLO" && s !== "EMPTY"))
      add(path, "Videos", ext, film[s] || title(s));
    else if (ext === "MUS" || ext === "SFX") {
      const b = lib.get(path)!;
      for (let offset = 0, index = 0; offset + 40 <= b.length; index++) {
        const size = dword(b, offset + 4),
          tag = ascii(b, offset, 4),
          name = ascii(b, offset + 8, 32);
        if (size < 40 || size > b.length - offset) break;
        const extra = { chunk: { index, offset, tag, name }, id: path + "#" + index, size };
        if (tag === "SONG") add(path, "Music", "Tracker", songs[name] || name, extra);
        else if (tag === "SMPL" || tag === "SPL2")
          add(path, "Sound effects", ext === "MUS" ? "Instruments" : basename(path), name, {
            ...extra,
            period: period(basename(path), index),
          });
        offset += size;
      }
      add(path, "Data files", "Audio banks", basename(path));
    } else if (ext === "WAV") add(path, "Sound effects", "CD samples", s);
    else if (ext === "SHR" && !/^COURS/.test(s))
      add(path, "Data files", "Archives", basename(path));
    else if (path.includes("1PLMAPS/")) add(path, "Data files", "Directions", s);
    else if (s.startsWith("COLLIS"))
      add(path, "Data files", "Surfaces", "Collision " + s.slice(-1));
    else
      add(
        path,
        "Data files",
        /CFG|TXT|INF|BAT|BIN|CUE/.test(ext) ? "Text" : ext === "EXE" ? "Programs" : "Other",
        basename(path),
      );
  }
  for (const t of cd)
    add("CD/Track " + t.number + ".cdda", "Music", "CD audio", "CD Track 0" + t.number, {
      cd: t,
      size: t.end - t.start,
    });
  const groups = [
    "Vehicles",
    "Drivers",
    "Menus & UI",
    "Tilesets",
    "Wallpapers",
    "Race tracks",
    "Bonus",
    "Unused",
    "Local",
    "CD",
    "MM2BIG.SFX",
    "MM2.SFX",
    "CD audio",
    "Tracker",
    "Surfaces",
    "Directions",
    "Audio banks",
  ];
  const rank = (a: Asset) => {
    const g = groups.indexOf(a.group);
    const v = Object.values(vehicles).indexOf(a.name);
    return types.indexOf(a.kind) * 10000 + (g < 0 ? 80 : g) * 100 + (v < 0 ? 99 : v);
  };
  return assets.sort((a, b) => rank(a) - rank(b));
}

export function info(a: Asset, b: Uint8Array): Record<string, string | number> {
  const data: Record<string, string | number> = {
    [a.chunk ? "Chunk size" : "File size"]: sizeText(a.chunk ? a.size : (b?.length ?? a.size)),
  };
  if (a.track) {
    if (a.track.number >= 0) {
      data["Track ID"] = a.track.number;
      data["Start grid"] = a.track.x + ", " + a.track.y;
    }
    data["Map"] = b[1] + " × " + b[3] + " tiles";
    data["Tileset"] = basename(a.track.sheet);
    data["Surfaces"] = basename(a.track.collision);
    if (a.track.number >= 0) data["CD track"] = 2 + (a.track.number % 5);
  }
  if (a.kind === "Courses")
    Object.assign(data, {
      Weather: ["Normal", "Icy", "Windy", "Stormy"][b[16]],
      Speed: word(b, 17) / 2 - 56 + " MPH",
      Acceleration: b[19],
      Grip: b[20],
      Route: word(b, 22) === 65535 ? "Invalid" : word(b, 22) + " squares",
    });
  if (a.chunk) {
    data["Chunk"] = a.chunk.tag + " #" + (a.chunk.index + 1);
    data["Name"] = ascii(b, a.chunk.offset + 8, 32);
    if (a.chunk.tag === "SONG") data["Channels"] = dword(b, a.chunk.offset + 0x448);
    else {
      const start = dword(b, a.chunk.offset + 40),
        count = dword(b, a.chunk.offset + 44);
      data.Samples = count;
      if (a.period) data.Period = a.period;
      data["Loop start"] = start === count ? "None" : start;
    }
  }
  return data;
}

// Link back to source material rather than making users retype DOS filenames.
export function related(a: Asset, assets: Asset[], b: Uint8Array) {
  const t = a.track;
  if (t)
    return assets.filter(
      (other) =>
        [t.sheet, t.collision, t.directions].includes(other.path) ||
        (t.number >= 0 && other.cd?.number === 2 + (t.number % 5)),
    );
  if (a.cd)
    return assets.filter(
      (other) =>
        other.track && other.track.number >= 0 && (other.track.number % 5) + 2 === a.cd!.number,
    );
  if (a.group === "Tilesets" || a.group === "Directions")
    return assets.filter(
      (other) => other.track?.sheet === a.path || other.track?.directions === a.path,
    );
  if (a.group === "Vehicles")
    return assets.filter(
      (other) => other !== a && other.group === "Vehicles" && other.name === a.name,
    );
  if (a.chunk?.tag === "SONG") {
    const p = a.chunk.offset + 40;
    const names = Array.from({ length: 31 }, (_, i) =>
      ascii(b, p + 34 * i, 32).toLowerCase(),
    ).filter(Boolean);
    return assets.filter(
      (other) =>
        other.path === a.path &&
        other.group === "Instruments" &&
        names.includes(other.name.toLowerCase()),
    );
  }
  return [];
}
