// Serves the unmodified files of ../../game (or MM2_GAME_DIR) to the pages of this server, in
// `vite` and `vite preview`. Nothing of it gets into the build. Everybody who can open the page can
// load the files, so give the server to your own network only.
// Paths are taken exclusively from the directory walk, never from a request.
import { createHash } from "node:crypto";
import { createReadStream, existsSync, readdirSync, statSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import { isIP } from "node:net";
import { resolve } from "node:path";
import { pipeline } from "node:stream/promises";
import type { Plugin } from "vite";

/** Larger files are CD images: not in the pack, read by ranges. The page knows the same number. */
const MAX_GAME_FILE = 64 << 20;
const GAME_FILE =
  /\.(PCX|WRD|DAT|MUS|SFX|CFG|BAT|TXT|INF|EXE|JNK|SHL|SHR|FMV|ZLO|CUE|BIN|WAV|BMP|ISO)$|(^|\/)1PLMAPS\/[^/]+$/i;

type Entry = { path: string; size: number };

function scan(root: string): { tag: string; files: Entry[] } {
  const files: Entry[] = [];
  const hash = createHash("sha1");
  const walk = (dir: string, depth: number) => {
    const items = readdirSync(resolve(root, dir), { withFileTypes: true });
    for (const item of items.sort((a, b) => (a.name < b.name ? -1 : 1))) {
      const path = dir ? dir + "/" + item.name : item.name;
      if (item.name.startsWith(".")) continue;
      if (item.isDirectory() && depth < 5) walk(path, depth + 1);
      if (!item.isFile() || !GAME_FILE.test(path)) continue;
      const { size, mtimeMs } = statSync(resolve(root, path));
      files.push({ path, size });
      hash.update(`${path}\0${size}\0${mtimeMs}\0`);
    }
  };
  if (existsSync(root)) walk("", 0);
  return { tag: hash.digest("hex").slice(0, 16), files };
}

/** Other host names could be a foreign page that points its own name at this machine. */
function trustedHost(header: string, allowed: true | string[] | undefined): boolean {
  if (!URL.canParse("http://" + header)) return false;
  const host = new URL("http://" + header).hostname;
  return (
    isIP(host.replace(/^\[|\]$/g, "")) !== 0 ||
    /(^|\.)(localhost|local)$/.test(host) ||
    allowed === true ||
    !!allowed?.some((name) => (name.startsWith(".") ? ("." + host).endsWith(name) : host === name))
  );
}

export function localLibrary(root = process.env.MM2_GAME_DIR || resolve(__dirname, "../../game")): Plugin {
  const handler = (allowed: true | string[] | undefined) => {
    let library = scan(root);
    return async (req: IncomingMessage, res: ServerResponse) => {
      res.setHeader("Cache-Control", "no-store");
      res.setHeader("Cross-Origin-Resource-Policy", "same-origin");
      const reject = () => {
        res.statusCode = 404;
        res.end();
      };
      const { host = "", origin } = req.headers;
      if (
        !trustedHost(host, allowed) ||
        req.headers["x-mm2"] !== "viewer" ||
        (origin && !["http://" + host, "https://" + host].includes(origin)) ||
        req.method !== "GET"
      )
        return reject();
      const send = async (files: Entry[], start = 0, end?: number) => {
        res.setHeader("Content-Type", "application/octet-stream");
        for (const file of files) {
          const last = (end ?? file.size) - 1;
          if (last < start) continue;
          await pipeline(createReadStream(resolve(root, file.path), { start, end: last }), res, { end: false });
        }
        res.end();
      };
      try {
        if (req.url === "/files") {
          library = scan(root);
          res.setHeader("Content-Type", "application/json");
          return res.end(JSON.stringify(library));
        }
        // All files of the game one after the other, in the order of the list.
        if (req.url === "/pack/" + library.tag) {
          res.setHeader("Cache-Control", "private, max-age=31536000, immutable");
          return await send(library.files.filter((f) => f.size <= MAX_GAME_FILE));
        }
        const range = req.url?.match(/^\/(\d+)\/(\d+)\/(\d+)$/);
        if (!range) return reject();
        const [, id, start, end] = range.map(Number);
        const file = library.files[id];
        if (!file || start >= end || end > file.size) return reject();
        await send([file], start, end);
      } catch {
        res.destroy(); // a file is gone, or the page is closed
      }
    };
  };
  return {
    name: "mm2-local-library",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/__mm2", handler(server.config.server.allowedHosts));
    },
    configurePreviewServer(server) {
      server.middlewares.use("/__mm2", handler(server.config.preview.allowedHosts));
    },
  };
}
