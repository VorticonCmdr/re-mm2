import { viewer_song, viewer_sample } from "../../wasm/mm2_web";
import { type Asset, stem } from "./catalog";
import { canvas } from "./render";
import { el, options, download, btn } from "./ui";
import { Download, Repeat } from "lucide";

// Standalone SMPLs store no pitch. The game chooses a period at the call site.
// The viewer lets the listener change this neutral preview rate.
const sampleRate = 11025;
function wav(pcm: Uint8Array, rate: number, channels = 1) {
  const header = new ArrayBuffer(44),
    v = new DataView(header);
  for (const [offset, str] of [
    [0, "RIFF"],
    [8, "WAVEfmt "],
    [36, "data"],
  ] as const)
    for (let i = 0; i < str.length; i++) v.setUint8(offset + i, str.charCodeAt(i));
  for (const [offset, n] of [
    [4, pcm.length + 36],
    [16, 16],
    [24, rate],
    [28, rate * channels * 2],
    [40, pcm.length],
  ])
    v.setUint32(offset, n, true);
  for (const [offset, n] of [
    [20, 1],
    [22, channels],
    [32, channels * 2],
    [34, 16],
  ])
    v.setUint16(offset, n, true);
  return new Blob([header, pcm.slice()], { type: "audio/wav" });
}
function sample(a: Asset, b: Uint8Array) {
  const p = a.chunk!.offset;
  return viewer_sample(b.subarray(p, p + a.size));
}
export function wave(data: Int8Array | Int16Array, small = false) {
  const width = small ? 360 : 1500,
    c = canvas(width, small ? 128 : 380),
    ctx = c.getContext("2d")!;
  const half = c.height / 2,
    step = width / Math.min(width / 5, data.length);
  const max = data instanceof Int8Array ? 128 : 32768;
  ctx.fillStyle = small && data instanceof Int8Array ? "#69dddc" : "#ffce42";
  for (let x = 0; x < width; x += step) {
    let peak = 0;
    for (
      let i = Math.floor((x * data.length) / width);
      i < Math.min(data.length, ((x + step) * data.length) / width);
      i++
    )
      peak = Math.max(peak, Math.abs(data[i]));
    const bar = Math.max(1, Math.sqrt(peak / max) * half);
    ctx.fillRect(x, half - bar, Math.max(1, step - 2), bar * 2);
  }
  return c;
}
export function sampleThumb(a: Asset, b: Uint8Array) {
  const data = a.chunk?.tag === "SONG" ? viewer_song(b, a.chunk.index) : sample(a, b);
  return wave(data, true);
}

async function decode(a: Asset, b: Uint8Array, signal: AbortSignal) {
  let blob: Blob,
    rate = 22050,
    data: Int16Array | Int8Array;
  if (a.cd) {
    const { source, start, end } = a.cd;
    const pcm = await source.read(start, end);
    if (signal.aborted) return;
    data = new Int16Array(pcm.buffer, pcm.byteOffset, pcm.length >> 1);
    rate = 44100;
    blob = wav(pcm, rate, 2);
  } else if (a.chunk?.tag === "SONG") {
    data = viewer_song(b, a.chunk.index);
    blob = wav(new Uint8Array(data.buffer), rate);
  } else if (a.chunk) {
    data = sample(a, b);
    rate = a.period ? Math.floor(3579968 / Math.min(856, Math.max(113, a.period))) : sampleRate;
    blob = wav(new Uint8Array(Int16Array.from(data, (x) => x * 256).buffer), rate);
  } else {
    blob = new Blob([b.slice()], { type: "audio/wav" });
    const decoded = await new OfflineAudioContext(1, 1, 44100).decodeAudioData(b.slice().buffer);
    if (signal.aborted) return;
    data = Int16Array.from(decoded.getChannelData(0), (v) => 32767 * v);
    rate = 0;
  }
  if (!data.length) throw Error("Empty sound");
  const url = URL.createObjectURL(blob),
    audio = el("audio");
  signal.addEventListener("abort", () => {
    audio.pause();
    audio.removeAttribute("src");
    audio.load();
    URL.revokeObjectURL(url);
  });
  audio.src = url;
  return { audio, blob, data, rate };
}

export async function listen(a: Asset, b: Uint8Array, signal: AbortSignal, finish: () => void) {
  const decoded = await decode(a, b, signal);
  if (!decoded) return;
  decoded.audio.onended = finish;
  await decoded.audio.play();
}

export async function player(
  a: Asset,
  b: Uint8Array,
  stage: HTMLElement,
  tools: HTMLElement,
  save: HTMLElement,
  signal: AbortSignal,
) {
  const result = await decode(a, b, signal);
  if (!result) return;
  const { audio, blob, data, rate } = result;
  const box = el("div", "player"),
    plot = el("div", "wave"),
    head = el("i");
  audio.controls = true;
  audio.preload = "auto";
  const loop = btn(
    "Loop playback",
    Repeat,
    () => {
      audio.loop = !audio.loop;
      loop.setAttribute("aria-pressed", String(audio.loop));
    },
    "Loop",
  );
  const speed = options(["0.5×", "0.75×", "1×", "1.25×", "1.5×", "2×"], "Playback rate", (v) => {
    audio.preservesPitch = false;
    audio.playbackRate = parseFloat(v);
  });
  speed.value = "1×";
  tools.append(loop, speed);
  plot.append(wave(data), head);
  plot.onclick = (e) => {
    if (Number.isFinite(audio.duration))
      audio.currentTime =
        (audio.duration * (e.clientX - plot.getBoundingClientRect().left)) / plot.clientWidth;
  };
  let raf = 0;
  function tick() {
    head.style.left = ((audio.currentTime / audio.duration) * 100 || 0) + "%";
    cancelAnimationFrame(raf);
    if (!audio.paused) raf = requestAnimationFrame(tick);
  }
  audio.onplay = audio.onseeked = audio.onended = tick;
  signal.addEventListener("abort", () => cancelAnimationFrame(raf));
  const label = rate
    ? rate.toLocaleString("en-US") +
      " Hz" +
      (a.cd
        ? " · Stereo"
        : a.chunk?.tag === "SONG"
          ? " · Tracker mix"
          : a.period
            ? " · Game pitch"
            : " · Preview pitch")
    : "WAV audio";
  box.append(el("h2", "", a.name), el("p", "muted", label), plot, audio);
  stage.replaceChildren(box);
  const exportBtn = btn(
    "Download WAV",
    Download,
    () => download(stem(a.path) + "-" + a.name + ".wav", blob),
    "Download WAV",
  );
  exportBtn.className = "primary";
  save.prepend(exportBtn);
}
