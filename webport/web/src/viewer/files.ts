import { serverListing, serverRange } from "../server-files";

// The same range reader works for picker Files and the files on the server.
// In particular, never allocate the whole mixed-mode CD image.
export type Source = {
  path: string;
  size: number;
  read(start: number, end: number): Promise<Uint8Array>;
};
// A CD archive contributes a directory of byte ranges, not a second installation.
// Resolve a member only when a consumer needs its bytes (e.g. to index a bank).
export class Library {
  private entries = new Map<string, { data?: Uint8Array; packed?: Uint8Array }>();
  set(path: string, data: Uint8Array) {
    this.entries.set(path, { data });
  }
  member(path: string, packed: Uint8Array) {
    this.entries.set(path, { packed });
  }
  has(path: string) {
    return this.entries.has(path);
  }
  keys() {
    return this.entries.keys();
  }
  sizeOf(path: string) {
    const e = this.entries.get(path);
    return e?.packed?.length ?? e?.data?.length ?? 0;
  }
  get(path: string) {
    const entry = this.entries.get(path);
    if (entry?.packed && !entry.data) entry.data = explode(entry.packed);
    return entry?.data;
  }
}
export type AudioTrack = { number: number; source: Source; start: number; end: number };

export async function localFiles(): Promise<Source[]> {
  return (await serverListing()).files.map((file, i) => ({
    ...file,
    read: async (a, b) => new Uint8Array(await serverRange(i, a, b)),
  }));
}

export function picked(files: FileList): Source[] {
  return Array.from(files, (f) => ({
    path: f.webkitRelativePath || f.name,
    size: f.size,
    async read(a, b) {
      return new Uint8Array(await f.slice(a, b).arrayBuffer());
    },
  }));
}

export const word = (b: Uint8Array, p: number) => b[p] | (b[p + 1] << 8);
export const dword = (b: Uint8Array, p: number) => word(b, p) + 65536 * word(b, p + 2);
export const ascii = (b: Uint8Array, p = 0, n = b.length) =>
  new TextDecoder("windows-1252")
    .decode(b.subarray(p, p + n))
    .split("\0")[0]
    .trim();
export const basename = (path: string) => path.split("/").pop()!;
function key(path: string) {
  const upper = path.toUpperCase().replaceAll("\\", "/");
  const folder = upper.match(
    /(?:^|\/)((?:MAPS|DATA|MUSIC|CONSTRUC|PRESENT|SHADOWS|SPRITES|GRFS|FMV|CFG|MM2CDAT|WAVBMP)\/.*)$/,
  )?.[1];
  if (folder) return folder;
  if (upper.includes("1PLMAPS/")) return "MAPS/1PLMAPS/" + basename(upper);
  const name = basename(upper);
  if (name.endsWith(".WRD")) return "MAPS/" + name;
  if (/^COLLIS\d\.DAT$/.test(name)) return "DATA/" + name;
  return name;
}

export async function readFiles(files: Source[]) {
  const library = new Library(),
    audio: AudioTrack[] = [],
    warnings: string[] = [];
  const candidates = files.filter(
    (f) =>
      f.size > 0 &&
      f.size < 16 * 1024 * 1024 &&
      /\.(PCX|WRD|DAT|MUS|SFX|CFG|BAT|TXT|INF|EXE|JNK|SHL|SHR|FMV|ZLO|CUE|WAV|BMP)$|\bCONTROL\.BIN$|1PLMAPS\//i.test(
        f.path,
      ),
  );
  // Bound concurrent file reads, and keep a stable order regardless of I/O timing.
  for (let i = 0; i < candidates.length; i += 16) {
    for (const [path, b] of await Promise.all(
      candidates.slice(i, i + 16).map(async (f) => [key(f.path), await f.read(0, f.size)] as const),
    ))
      library.set(path, b);
  }
  for (const image of files.filter((f) => /\.(BIN|ISO)$/i.test(f.path) && f.size > 1024 * 1024)) {
    const cue = /\.BIN$/i.test(image.path)
      ? library.get(key(image.path).replace(/BIN$/, "CUE"))
      : undefined;
    if (cue) {
      const starts = Array.from(
        ascii(cue).matchAll(/TRACK\s+(\d+)\s+AUDIO\s+INDEX\s+01\s+(\d+):(\d+):(\d+)/gi),
        ([, n, m, s, f]) => ({ number: +n, start: ((+m * 60 + +s) * 75 + +f) * 2352 }),
      );
      starts.forEach(({ number, start }, i) => {
        const end = starts[i + 1]?.start ?? image.size;
        if (start < end && end <= image.size) audio.push({ number, start, end, source: image });
      });
    }
    try {
      await readDisc(image, library);
    } catch {
      warnings.push("Could not read the CD data session.");
    }
  }
  for (const path of [...library.keys()]) {
    if (!path.endsWith(".SHR") || /COURS\d+\.SHR$/.test(path)) continue;
    const b = library.get(path)!;
    try {
      for (let p = 0x38; p + 48 <= b.length; ) {
        const name = ascii(b, p, 16).toUpperCase(),
          len = dword(b, p + 20);
        if (!/^[A-Z0-9_.-]+$/.test(name) || !len || p + 48 + len > b.length) throw Error();
        const target = path.slice(0, path.lastIndexOf("/") + 1) + name;
        if (!library.has(target)) library.member(target, b.subarray(p + 48, p + 48 + len));
        p += 48 + len;
      }
    } catch {
      warnings.push("Could not read " + path);
    }
  }
  return { library, audio, warnings };
}

// ISO9660 data track, either plain sectors or raw MODE1/2352 with a 16-byte header.
async function readDisc(image: Source, library: Library) {
  const raw = /\.bin$/i.test(image.path),
    stride = raw ? 2352 : 2048;
  async function extent(lba: number, length: number) {
    const count = Math.ceil(length / 2048),
      end = (lba + count) * stride;
    if (length > 16 * 1024 * 1024 || end > image.size || !length) throw Error();
    const bytes = await image.read(lba * stride, end);
    if (!raw) return bytes.subarray(0, length);
    const out = new Uint8Array(count * 2048);
    for (let i = 0; i < count; i++)
      out.set(bytes.subarray(i * stride + 16, i * stride + 2064), i * 2048);
    return out.subarray(0, length);
  }
  const header = await extent(16, 2048);
  if (ascii(header, 1, 5) !== "CD001") throw Error();
  async function walk(lba: number, size: number, path = "") {
    const dir = await extent(lba, size);
    for (let p = 0; p < dir.length; ) {
      const n = dir[p];
      if (!n) {
        p += 2048 - (p % 2048);
        continue;
      }
      const start = dword(dir, p + 2),
        length = dword(dir, p + 10),
        folder = dir[p + 25] & 2;
      const name = ascii(dir, p + 33, dir[p + 32])
        .replace(/;\d+$/, "")
        .replace(/\.$/, "");
      p += n;
      if (!/^[A-Z0-9_.-]+$/.test(name) || name.startsWith(".")) continue;
      const full = path + name;
      if (folder) {
        if (path.split("/").length < 5 && /^(MM2|FMV|WAVBMP|MM2CDAT|MM2\/.*)$/.test(full))
          await walk(start, length, full + "/");
      } else if (/\.(ZLO|DAT|BMP|WAV|SHR)$/.test(name) && length) {
        const target = key(full);
        if (!library.has(target)) library.set(target, await extent(start, length));
      }
    }
  }
  await walk(dword(header, 158), dword(header, 166));
}

// MM2's PKWARE DCL variant, ported from docs/tools/unpack_shr.py. Literal
// bytes are unencoded. Only entries absent from the installation need decoding.
function huffman(runs: number[]) {
  const lengths = runs.flatMap((x) => Array(1 + (x >> 4)).fill(x & 15));
  return Array.from({ length: 14 }, (_, i) => lengths.flatMap((n, s) => (n === i ? [s] : [])));
}
const lengths = huffman([2, 35, 36, 53, 38, 23]),
  distances = huffman([2, 20, 53, 230, 247, 151, 248]);
function explode(b: Uint8Array) {
  if (b[0] !== 0 || b[1] < 4 || b[1] > 6) throw Error();
  let pos = 16,
    size = 0;
  const out = new Uint8Array(Math.min(16 * 1024 * 1024, b.length * 520));
  function bits(n: number) {
    if (pos + n > b.length * 8) throw Error();
    const v = word(b, pos >> 3) >> (pos % 8);
    pos += n;
    return v & ((1 << n) - 1);
  }
  function symbol(table: number[][]) {
    let code = 0;
    for (let i = 1; i < table.length; i++) {
      const group = table[i];
      code = code * 2 + (bits(1) ^ 1);
      if (code < group.length) return group[code];
      code -= group.length;
    }
    throw Error();
  }
  while (size < out.length) {
    if (!bits(1)) {
      out[size++] = bits(8);
      continue;
    }
    const s = symbol(lengths);
    const n =
      [3, 2, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24, 40, 72, 136, 264][s] + bits(Math.max(0, s - 7));
    if (n === 519) return out.slice(0, size);
    const k = n === 2 ? 2 : b[1],
      distance = (symbol(distances) << k) + bits(k) + 1;
    if (distance > size) throw Error();
    for (let i = 0; i < n; i++, size++) out[size] = out[size - distance];
  }
  throw Error();
}
