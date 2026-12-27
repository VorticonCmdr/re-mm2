// Web Audio output for the game: the samples the core has mixed, and music from the player's own
// CD image.

import type { Disc } from "./files";

/** Seconds queued ahead when playing begins or has run dry, and the most to queue. */
const LEAD = 0.06;
const MAX_LEAD = 0.25;

/** Plays consecutive chunks without gaps on one AudioContext. */
class Queue {
  next = 0;

  constructor(
    readonly ctx: AudioContext,
    readonly out: AudioNode,
  ) {}

  /** Queue 16-bit samples, interleaved if there are two channels. */
  push(pcm: Int16Array, channels: number): AudioBufferSourceNode {
    const frames = pcm.length / channels;
    const buffer = this.ctx.createBuffer(channels, frames, this.ctx.sampleRate);
    for (let c = 0; c < channels; c++) {
      const data = buffer.getChannelData(c);
      for (let i = 0; i < frames; i++) data[i] = pcm[i * channels + c] / 32768;
    }
    const source = this.ctx.createBufferSource();
    source.buffer = buffer;
    source.connect(this.out);
    if (this.next <= this.ctx.currentTime) this.next = this.ctx.currentTime + LEAD;
    source.start(this.next);
    this.next += frames / this.ctx.sampleRate;
    return source;
  }
}

/** The mixed sound. Its AudioContext runs at the mixer's rate, so that the browser resamples one
 *  continuous stream and not every chunk by itself. */
export class AudioSink {
  private queue: Queue;
  private gain: GainNode;

  constructor(mixRate: number) {
    const ctx = new AudioContext({ sampleRate: mixRate });
    this.gain = ctx.createGain();
    this.gain.connect(ctx.destination);
    this.queue = new Queue(ctx, this.gain);
  }

  /** The player's volume, 0 to 1. */
  set volume(volume: number) {
    this.gain.gain.value = volume;
  }

  /** The browser still waits for a click or key. */
  get blocked(): boolean {
    return this.queue.ctx.state !== "running";
  }

  pause(): Promise<void> {
    return this.queue.ctx.suspend();
  }

  close(): Promise<void> {
    return this.queue.ctx.close();
  }

  /** Must be called from a user gesture (browser autoplay policy). */
  start(): Promise<void> {
    return this.queue.ctx.resume();
  }

  /** Play what the core has produced. A chunk is dropped when the game runs ahead of the clock. */
  play(pcm: Int16Array): void {
    const { ctx, next } = this.queue;
    if (pcm.length === 0 || ctx.state !== "running" || next > ctx.currentTime + MAX_LEAD) return;
    this.queue.push(pcm, 1);
  }
}

const SECTOR_BYTES = 2352;
/** Sectors read at once: two seconds. */
const CD_CHUNK = 150;

/** Plays audio tracks from a raw CD image as the core's CD drive asks. */
export class CdPlayer {
  private ctx = new AudioContext({ sampleRate: 44100 });
  private gain = this.ctx.createGain();
  private serial = 0;
  private playing = false;
  private sources = new Set<AudioBufferSourceNode>();

  /** The player's volume, 0 to 1. */
  volume = 1;

  constructor(private image: Disc) {
    this.gain.connect(this.ctx.destination);
  }

  pause(): Promise<void> {
    return this.ctx.suspend();
  }

  close(): Promise<void> {
    this.playing = false;
    return this.ctx.close();
  }

  start(): Promise<void> {
    return this.ctx.resume();
  }

  /** Follow the drive; see `Game.cd_output`. */
  update([serial, playing, start, end, volume]: Uint32Array | number[]): void {
    this.gain.gain.value = (volume / 255) * this.volume;
    if (serial === this.serial && !!playing === this.playing) return;
    this.serial = serial;
    this.playing = !!playing;
    for (const source of this.sources) source.stop();
    this.sources.clear();
    if (playing) this.stream(serial, start, end).catch((e) => console.warn("The CD music stopped:", e));
  }

  private async stream(serial: number, start: number, end: number): Promise<void> {
    const queue = new Queue(this.ctx, this.gain);
    const current = () => this.playing && this.serial === serial;
    for (let at = start; at < end; at += CD_CHUNK) {
      const last = Math.min(at + CD_CHUNK, end);
      const bytes = await this.image.slice(at * SECTOR_BYTES, last * SECTOR_BYTES).arrayBuffer();
      if (!current()) return;
      if (bytes.byteLength < 4) return;
      const source = queue.push(new Int16Array(bytes, 0, (bytes.byteLength >> 2) * 2), 2);
      this.sources.add(source);
      source.onended = () => this.sources.delete(source);
      // Stay about two seconds ahead.
      while (queue.next > this.ctx.currentTime + 2) {
        await new Promise((done) => setTimeout(done, 200));
        if (!current()) return;
      }
    }
  }
}
