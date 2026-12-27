// The original files, if the server has them in its game/ folder (see local-library.ts).
export type Listing = { tag: string; files: { path: string; size: number }[] };

/** Larger files are CD images, never files of the game. */
export const MAX_GAME_FILE = 64 << 20;

async function get(path: string): Promise<Response> {
  const res = await fetch("/__mm2/" + path, { headers: { "X-MM2": "viewer" } });
  if (!res.ok) throw Error(`The server did not send ${path}.`);
  return res;
}

/** What the server has; nothing if it is a plain web server. */
export async function serverListing(): Promise<Listing> {
  try {
    const listing = await (await get("files")).json();
    if (Array.isArray(listing.files)) return listing;
  } catch {
    // Not our server, or it answers unknown addresses with a page.
  }
  return { tag: "", files: [] };
}

/** Bytes of the file with this number in the listing. */
export async function serverRange(id: number, start: number, end: number): Promise<ArrayBuffer> {
  return start < end ? (await get(`${id}/${start}/${end}`)).arrayBuffer() : new ArrayBuffer(0);
}

/** All files except CD images, in one download. */
export async function serverPack(
  { tag, files }: Listing,
  progress: (part: number) => void,
): Promise<Map<string, Uint8Array>> {
  const wanted = files.filter((f) => f.size <= MAX_GAME_FILE);
  const all = new Uint8Array(wanted.reduce((n, f) => n + f.size, 0));
  const reader = (await get("pack/" + tag)).body!.getReader();
  let at = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    if (at + value.length > all.length) throw Error("The game files on the server changed.");
    all.set(value, at);
    at += value.length;
    progress(at / all.length);
  }
  if (at !== all.length) throw Error("The download of the game files stopped early.");
  const out = new Map<string, Uint8Array>();
  at = 0;
  for (const f of wanted) out.set(f.path, all.subarray(at, (at += f.size)));
  return out;
}
