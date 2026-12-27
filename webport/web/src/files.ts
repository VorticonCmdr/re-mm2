// Where the original game files come from: the server's game/ folder, a folder, .zip or files that the
// player gives (kept in this browser for the next visit), never the web port itself.
import { unzip } from "fflate";
import { MAX_GAME_FILE, serverListing, serverPack, serverRange } from "./server-files";

/** A CD image of which only the needed parts are read; a `Blob` is one. */
export interface Disc {
  size: number;
  slice(start: number, end: number): { arrayBuffer(): Promise<ArrayBuffer> };
}
export interface Cd {
  /** The text of the `.cue` sheet. */
  cue: string;
  image: Disc;
}
export interface GameFiles {
  from: "server" | "browser";
  files: Map<string, Uint8Array>;
  cd?: Cd;
}
/** A file that the player gave, with its path in the folder. */
export interface Given {
  path: string;
  data: Blob;
}

const name = (path: string) => path.split(/[\\/]/).pop()!.toLowerCase();
const imageOf = (cue: string) => name(/^\s*FILE\s+"?([^"\r\n]+?)"?\s+BINARY/im.exec(cue)?.[1] ?? "");

export async function fromServer(progress: (part: number) => void): Promise<GameFiles | null> {
  const listing = await serverListing();
  if (!listing.files.some((f) => name(f.path) === "_mm2_.exe")) return null;
  const files = await serverPack(listing, progress);
  let cd: Cd | undefined;
  for (const [path, bytes] of files) {
    if (!/\.cue$/i.test(path)) continue;
    const cue = new TextDecoder().decode(bytes);
    const id = listing.files.findIndex((f) => name(f.path) === imageOf(cue));
    if (id < 0) continue;
    const image: Disc = {
      size: listing.files[id].size,
      slice: (a, b) => ({ arrayBuffer: () => serverRange(id, a, Math.min(b, image.size)) }),
    };
    cd = { cue, image };
    break;
  }
  return { from: "server", files, cd };
}

/** Sort what the player gave into game files and the CD. */
export async function fromPlayer(given: Given[], progress: (part: number) => void): Promise<GameFiles> {
  const all: Given[] = [];
  for (const g of given) all.push(...(/\.zip$/i.test(g.path) ? await unpack(g.data) : [g]));
  const files = new Map<string, Uint8Array>();
  let cd: Cd | undefined;
  for (const [i, { path, data }] of all.entries()) {
    if (/\.cue$/i.test(path)) {
      const cue = await data.text();
      const image = all.find((g) => name(g.path) === imageOf(cue));
      if (image) cd = { cue, image: image.data };
    }
    if (data.size <= MAX_GAME_FILE) files.set(path, new Uint8Array(await data.arrayBuffer()));
    progress((i + 1) / all.length);
  }
  return { from: "browser", files, cd };
}

async function unpack(zip: Blob): Promise<Given[]> {
  const bytes = new Uint8Array(await zip.arrayBuffer());
  const members = await new Promise<Record<string, Uint8Array>>((done, fail) =>
    unzip(bytes, (error, out) => (error ? fail(Error("This .zip cannot be opened.")) : done(out))),
  );
  return Object.entries(members)
    .filter(([path]) => !path.endsWith("/"))
    .map(([path, data]) => ({ path, data: new Blob([data as Uint8Array<ArrayBuffer>]) }));
}

/** Everything under the dropped files and folders. */
export async function dropped(items: DataTransferItemList): Promise<Given[]> {
  // All entries must be taken before the first wait: the list is empty afterwards.
  const entries = [...items].map((i) => i.webkitGetAsEntry()).filter((e) => e !== null);
  const out: Given[] = [];
  const walk = async (entry: FileSystemEntry): Promise<void> => {
    const path = entry.fullPath.replace(/^\//, "");
    if (entry.isFile) {
      const data = await new Promise<File>((done, fail) => (entry as FileSystemFileEntry).file(done, fail));
      out.push({ path, data });
      return;
    }
    const reader = (entry as FileSystemDirectoryEntry).createReader();
    for (;;) {
      const some = await new Promise<FileSystemEntry[]>((done, fail) => reader.readEntries(done, fail));
      if (!some.length) return;
      for (const e of some) await walk(e);
    }
  };
  for (const e of entries) await walk(e);
  return out;
}

/** What is wrong with these files, in words for the player; nothing if the game can start. */
export function problem({ files, cd }: GameFiles): string | null {
  const paths = [...files.keys()].map((p) => "/" + p.replaceAll("\\", "/").toUpperCase());
  if (!paths.some((p) => p.endsWith("/_MM2_.EXE"))) {
    if (cd) return "That is only the CD. The installed game is needed too: choose the folder with _MM2_.EXE in it.";
    if (!paths.length) return "There are no game files in there.";
    return "There is no _MM2_.EXE in there. Choose the folder where the DOS game is installed, often called MM2.";
  }
  const missing = ["GRFS", "MAPS", "MUSIC", "PRESENT", "SPRITES", "DATA"].filter(
    (folder) => !paths.some((p) => p.includes(`/${folder}/`)),
  );
  if (missing.length)
    return `This copy is not complete. Missing: ${missing.join(", ")}. Choose the whole folder, not single files.`;
  return null;
}

/** One file by its path in the game's folder. */
export function find({ files }: GameFiles, path: string): Uint8Array | undefined {
  for (const [key, bytes] of files)
    if (("/" + key.replaceAll("\\", "/").toUpperCase()).endsWith("/" + path)) return bytes;
}

// ---- the copy in this browser

function store<T>(mode: IDBTransactionMode, use: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return new Promise((done, fail) => {
    const open = indexedDB.open("mm2", 1);
    open.onupgradeneeded = () => open.result.createObjectStore("files");
    open.onerror = () => fail(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const tx = db.transaction("files", mode);
      const request = use(tx.objectStore("files"));
      tx.oncomplete = () => (db.close(), done(request.result));
      tx.onabort = tx.onerror = () => (db.close(), fail(tx.error));
    };
  });
}

/** Keep the files for the next visit. The CD is large; without room for it the game alone is kept. */
export async function remember({ files, cd }: GameFiles): Promise<boolean> {
  for (const disc of cd ? [cd, undefined] : [undefined]) {
    try {
      await store("readwrite", (s) => s.put({ files, cd: disc }, "game"));
      return true;
    } catch {
      // No room, or a private window.
    }
  }
  return false;
}
export async function remembered(): Promise<GameFiles | null> {
  try {
    const found = await store("readonly", (s) => s.get("game"));
    return found ? { from: "browser", files: found.files, cd: found.cd } : null;
  } catch {
    return null;
  }
}
export async function forget(): Promise<void> {
  await store("readwrite", (s) => s.delete("game")).catch(() => {});
}
