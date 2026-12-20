// The machinery behind the demo videos (demo-video-v1.ts, demo-video-v2.ts;
// see demo/README.md): the overlay drawn over the app (cursor, captions,
// keycaps, a stand-in spreadsheet, title cards and zoom), a recorder taking
// timestamped screenshots, and record(), which runs a tour and turns its
// frames into an H.264 MP4 with a soundtrack from demo-music.ts.
//
// Runs the app in Wails server mode (see app.ts) and drives it in WebKit like a
// person would: a drawn cursor glides to each button, text is typed at a human
// pace, and captions explain each step. Frames are screenshots taken as fast as
// WebKit gives them (about 30 a second at 1920×1080) with their timestamps, so
// the video plays back in real time.

import { mkdir, rm } from "node:fs/promises";
import { join } from "node:path";
import { webkit, type Locator, type Page } from "playwright";
import { root, startApp } from "./app";

const outDir = join(root, "demo");
const framesDir = join(outDir, "frames");

// 1536×864 CSS pixels at 1.25× is 1920×1080: 16:9, and close to the app's
// default 1440×900 window.
const viewport = { width: 1536, height: 864 };
const deviceScaleFactor = 1.25;

// ─── Overlay: cursor, captions, keycaps, spreadsheet, cards and zoom ────────

// Lives outside #app so zooming the app doesn't move it.
const overlayCss = `
#demo { position: fixed; inset: 0; pointer-events: none; z-index: 2147483000; font-family: var(--ui); }
#app { transform-origin: 0 0; transition: transform 1100ms cubic-bezier(.45,.05,.2,1); }
#demo-cursor { position: absolute; left: 0; top: 0; width: 28px; height: 28px;
  transform: translate(980px, 560px); transition: transform var(--dur, 700ms) cubic-bezier(.45,.05,.25,1), opacity 400ms;
  filter: drop-shadow(0 2px 3px rgba(0,0,0,.35)); }
#demo-card.on ~ #demo-cursor { opacity: 0; }
#demo-cursor svg { transform-origin: 4px 3px; transition: transform 110ms; }
#demo-cursor.down svg { transform: scale(.8); }
.demo-ripple { position: absolute; width: 46px; height: 46px; margin: -23px 0 0 -23px; border-radius: 50%;
  border: 3px solid rgba(193,105,79,.9); animation: demo-ripple 600ms ease-out forwards; }
@keyframes demo-ripple { from { transform: scale(.2); opacity: 1 } to { transform: scale(1.45); opacity: 0 } }
#demo-caption { position: absolute; left: 50%; bottom: 44px; transform: translate(-50%, 24px); opacity: 0;
  transition: opacity 500ms, transform 600ms cubic-bezier(.2,.8,.2,1);
  background: rgba(43,33,24,.92); color: #fff; border-radius: 18px; padding: 15px 28px 17px;
  box-shadow: 0 20px 50px -12px rgba(43,33,24,.55); max-width: 960px; text-align: center; white-space: nowrap; }
#demo-caption.on { opacity: 1; transform: translate(-50%, 0); }
#demo-caption .t { font-size: 25px; font-weight: 650; letter-spacing: -.01em; }
#demo-caption .n { display: inline-block; font-size: 14px; font-weight: 700; color: #2b2118; background: #d99e82;
  border-radius: 999px; padding: 2px 10px; margin-right: 12px; vertical-align: 4px; }
#demo-caption .s { font-size: 16px; color: #f6e3cc; margin-top: 6px; }
/* Room to scroll the last line up above the caption. */
.cm-content { padding-bottom: 45vh !important; }
#demo-card { position: absolute; inset: 0; display: grid; place-items: center; text-align: center; opacity: 0;
  transition: opacity 900ms ease; color: #2b2118;
  background: radial-gradient(1200px 700px at 50% 40%, #fffdf9 0%, #f7f1e8 55%, #f0e2cf 100%); }
#demo-card.on { opacity: 1; }
#demo-card > div > * { opacity: 0; transform: translateY(18px); }
#demo-card.on > div > * { animation: demo-rise 900ms cubic-bezier(.2,.8,.2,1) forwards; }
#demo-card.on > div > :nth-child(2) { animation-delay: 150ms; }
#demo-card.on > div > :nth-child(3) { animation-delay: 300ms; }
#demo-card.on > div > :nth-child(4) { animation-delay: 450ms; }
@keyframes demo-rise { to { opacity: 1; transform: none; } }
#demo-card img { width: 150px; height: 150px; }
#demo-card h1 { font-family: var(--writing); font-size: 84px; font-weight: 700; color: #8b5528; margin: 14px 0 6px;
  letter-spacing: -.01em; }
#demo-card p { font-size: 27px; color: #6e5a48; margin: 0; }
#demo-card .small { font-size: 19px; color: #8a7663; margin-top: 30px; line-height: 1.7; }
#demo-card code { font-family: var(--mono); font-size: 18px; background: #f6e3cc; color: #8b5528;
  padding: 4px 10px; border-radius: 8px; }
#demo-key { position: absolute; left: 50%; bottom: 150px; display: flex; gap: 10px; opacity: 0;
  transform: translate(-50%, 14px) scale(.92); transition: opacity 250ms, transform 300ms cubic-bezier(.2,.8,.2,1); }
#demo-key.on { opacity: 1; transform: translate(-50%, 0); }
#demo-key kbd { font: 650 30px/1 var(--ui); min-width: 30px; padding: 12px 16px 14px; text-align: center;
  color: #2b2118; background: #fffdf9; border: 1px solid #d8c8b4; border-bottom-width: 4px; border-radius: 12px;
  box-shadow: 0 14px 30px -10px rgba(43,33,24,.45); }
/* A stand-in spreadsheet window to copy cells from. */
#demo-sheet { position: absolute; right: 64px; top: 190px; width: 660px; border-radius: 12px; overflow: hidden;
  background: #fff; color: #202124; font-family: -apple-system, "Helvetica Neue", sans-serif;
  box-shadow: 0 30px 80px -20px rgba(0,0,0,.45), 0 0 0 1px rgba(0,0,0,.1);
  opacity: 0; transform: translateX(90px); transition: opacity 500ms, transform 650ms cubic-bezier(.2,.8,.2,1); }
#demo-sheet.on { opacity: 1; transform: none; }
#demo-sheet .bar { display: flex; align-items: center; gap: 12px; padding: 11px 14px; font-size: 14px;
  background: #f1f3f4; color: #3c4043; border-bottom: 1px solid #dadce0; }
#demo-sheet .dots { display: flex; gap: 7px; margin-right: 6px; }
#demo-sheet .dots i { width: 12px; height: 12px; border-radius: 50%; background: #ff5f57; }
#demo-sheet .dots i + i { background: #febc2e; }
#demo-sheet .dots i + i + i { background: #28c840; }
#demo-sheet .icon { width: 16px; height: 20px; border-radius: 3px; background: #1e8e3e; }
#demo-sheet table { border-collapse: collapse; width: 100%; table-layout: fixed; font-size: 15px; }
#demo-sheet th { height: 24px; font-size: 12px; font-weight: 500; color: #5f6368; background: #f8f9fa;
  border: 1px solid #e0e3e7; }
#demo-sheet th:first-child { width: 42px; }
#demo-sheet td { height: 36px; padding: 0 10px; border: 1px solid #e0e3e7; white-space: nowrap; overflow: hidden;
  transition: background 120ms; }
#demo-sheet tr:nth-child(2) td { font-weight: 600; }
#demo-sheet td.sel { background: #e8f0fe; }
#demo-sheet.copied td.sel { box-shadow: inset 0 0 0 1px #1a73e8; }
`;

const cursorSvg = `<svg width="28" height="28" viewBox="0 0 28 28"><path d="M4 2.5 L4 22 L9.2 17.4 L12.6 25.2
  L16.2 23.7 L12.9 16.1 L20 16.1 Z" fill="#1d1712" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/></svg>`;

export type Rect = { x: number; y: number; width: number; height: number };

export class Demo {
  step = 0;
  constructor(private page: Page) {}

  async install() {
    await this.page.addStyleTag({ content: overlayCss });
    await this.page.evaluate((cursor) => {
      const layer = document.createElement("div");
      layer.id = "demo";
      layer.innerHTML = `<div id="demo-card"></div><div id="demo-caption"></div>
        <div id="demo-sheet"></div><div id="demo-key"></div><div id="demo-cursor">${cursor}</div>`;
      document.documentElement.append(layer);
    }, cursorSvg);
  }

  wait = (ms: number) => this.page.waitForTimeout(ms);

  // caption shows a numbered step: a title and a line of explanation.
  async caption(title: string, sub: string) {
    this.step++;
    await this.page.evaluate(
      ([n, title, sub]) => {
        const c = document.getElementById("demo-caption")!;
        const show = () => {
          c.innerHTML = `<div class="t"><span class="n">${n}</span>${title}</div><div class="s">${sub}</div>`;
          c.classList.add("on");
        };
        if (c.classList.contains("on")) {
          c.classList.remove("on");
          setTimeout(show, 450);
        } else show();
      },
      [this.step, title, sub] as const,
    );
    await this.wait(1100);
  }

  async hideCaption() {
    await this.page.evaluate(() => document.getElementById("demo-caption")!.classList.remove("on"));
    await this.wait(500);
  }

  async card(html: string) {
    await this.page.evaluate((html) => {
      const c = document.getElementById("demo-card")!;
      c.innerHTML = `<div>${html}</div>`;
      c.classList.add("on");
    }, html);
  }

  async hideCard() {
    await this.page.evaluate(() => document.getElementById("demo-card")!.classList.remove("on"));
    await this.wait(900);
  }

  // keys shows a keyboard shortcut for a moment, for keys pressed off screen.
  async keys(...keys: string[]) {
    await this.page.evaluate((keys) => {
      const k = document.getElementById("demo-key")!;
      k.innerHTML = keys.map((c) => `<kbd>${c}</kbd>`).join("");
      k.classList.add("on");
      setTimeout(() => k.classList.remove("on"), 1300);
    }, keys);
    await this.wait(400);
  }

  // sheet slides in a spreadsheet window holding rows; sheet() slides it away.
  async sheet(title: string, rows?: string[][]) {
    await this.page.evaluate(
      ([title, rows]) => {
        const s = document.getElementById("demo-sheet")!;
        if (!rows) {
          s.classList.remove("on");
          return;
        }
        const letters = rows[0].map((_, c) => `<th>${String.fromCharCode(65 + c)}</th>`).join("");
        const body = rows
          .map(
            (row, r) =>
              `<tr><th>${r + 1}</th>${row.map((v, c) => `<td data-rc="${r}:${c}">${v}</td>`).join("")}</tr>`,
          )
          .join("");
        s.innerHTML = `<div class="bar"><span class="dots"><i></i><i></i><i></i></span>
          <span class="icon"></span>${title}</div><table><tr><th></th>${letters}</tr>${body}</table>`;
        s.classList.remove("copied");
        s.classList.add("on");
      },
      [title, rows ?? null] as const,
    );
    await this.wait(800);
  }

  // selectCells drags across the spreadsheet from A1 to the cell at row r,
  // column c, highlighting the cells as it goes.
  async selectCells(r: number, c: number) {
    const cell = (r: number, c: number) => this.page.locator(`#demo-sheet td[data-rc="${r}:${c}"]`);
    const highlight = (r: number, c: number) =>
      this.page.evaluate(
        ([r, c]) => {
          for (const td of document.querySelectorAll<HTMLElement>("#demo-sheet td")) {
            const [tr, tc] = td.dataset.rc!.split(":").map(Number);
            td.classList.toggle("sel", tr <= r && tc <= c);
          }
        },
        [r, c],
      );
    await this.point(cell(0, 0), 800);
    await this.wait(150);
    await highlight(0, 0);
    const steps = Math.max(r, c);
    for (let i = 1; i <= steps; i++) {
      const [ri, ci] = [Math.round((i * r) / steps), Math.round((i * c) / steps)];
      await this.point(cell(ri, ci), 170);
      await highlight(ri, ci);
    }
    await this.wait(300);
  }

  private async center(target: Locator | { x: number; y: number }) {
    if (!("boundingBox" in target)) return target;
    await target.scrollIntoViewIfNeeded();
    const box = await target.boundingBox();
    if (!box) throw new Error(`${target} isn't visible`);
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  }

  // point glides the cursor to the target and hovers it.
  async point(target: Locator | { x: number; y: number }, ms = 700) {
    const { x, y } = await this.center(target);
    await this.page.evaluate(
      ([x, y, ms]) => {
        const c = document.getElementById("demo-cursor")!;
        c.style.setProperty("--dur", `${ms}ms`);
        c.style.transform = `translate(${x - 4}px, ${y - 3}px)`;
      },
      [x, y, ms],
    );
    await this.wait(ms + 40);
    await this.page.mouse.move(x, y);
    return { x, y };
  }

  async click(target: Locator | { x: number; y: number }, ms = 700, count = 1) {
    const { x, y } = await this.point(target, ms);
    await this.wait(120);
    await this.page.evaluate(
      ([x, y]) => {
        const c = document.getElementById("demo-cursor")!;
        c.classList.add("down");
        const r = document.createElement("div");
        r.className = "demo-ripple";
        r.style.left = `${x}px`;
        r.style.top = `${y}px`;
        document.getElementById("demo")!.append(r);
        setTimeout(() => r.remove(), 700);
        setTimeout(() => c.classList.remove("down"), 140);
      },
      [x, y],
    );
    await this.page.mouse.click(x, y, { clickCount: count });
    await this.wait(250);
  }

  // type enters text at a human pace: quick runs, small pauses at spaces and
  // longer ones after punctuation.
  async type(text: string, speed = 1) {
    for (const ch of text) {
      if (ch === "\n") await this.page.keyboard.press("Enter");
      else await this.page.keyboard.type(ch);
      let ms = 16 + Math.random() * 26;
      if (ch === " ") ms += 15;
      if (/[.,;:!?]/.test(ch)) ms += 90;
      if (ch === "\n") {
        ms += 150;
        await this.keepVisible();
      }
      await this.wait(ms / speed);
    }
  }

  // keepVisible scrolls the editor so the cursor stays clear of the caption.
  async keepVisible() {
    await this.page.evaluate(() => {
      const sel = getSelection();
      if (!sel?.rangeCount) return;
      const range = sel.getRangeAt(0);
      let rect = range.getBoundingClientRect();
      // A caret on an empty line has no box of its own; use the line's.
      if (!rect.height) {
        const node = range.startContainer;
        rect = (node instanceof Element ? node : node.parentElement!).getBoundingClientRect();
      }
      const limit = innerHeight - 300;
      if (rect.bottom > limit) {
        document
          .querySelector(".cm-scroller")!
          .scrollBy({ top: rect.bottom - limit + 120, behavior: "smooth" });
      }
    });
  }

  // zoom eases the app in so rect fills the frame; zoom() eases back out.
  async zoom(rect?: Rect, max = 2) {
    await this.page.evaluate(
      ([rect, max, w, h]) => {
        const app = document.getElementById("app")!;
        if (!rect) {
          app.style.transform = "";
          return;
        }
        const s = Math.min(max, w / rect.width, h / rect.height);
        const clamp = (v: number, lo: number) => Math.min(0, Math.max(lo, v));
        const tx = clamp(w / 2 - (rect.x + rect.width / 2) * s, w - w * s);
        const ty = clamp(h / 2 - (rect.y + rect.height / 2) * s, h - h * s);
        app.style.transform = `translate(${tx}px, ${ty}px) scale(${s})`;
      },
      [rect ?? null, max, viewport.width, viewport.height] as const,
    );
    await this.wait(1200);
  }
}

// ─── Recorder ────────────────────────────────────────────────────────────────

class Recorder {
  private times: number[] = [];
  private writes: Promise<number>[] = [];
  private running = false;
  private loop?: Promise<void>;

  constructor(private page: Page) {}

  start() {
    this.running = true;
    this.loop = (async () => {
      while (this.running) {
        const t = performance.now();
        const jpeg = await this.page.screenshot({
          type: "jpeg",
          quality: 92,
          scale: "device",
          caret: "initial",
        });
        const name = `f${String(this.times.length).padStart(6, "0")}.jpg`;
        this.times.push(t);
        this.writes.push(Bun.write(join(framesDir, name), jpeg));
      }
    })();
  }

  // stop ends the capture and writes the ffmpeg concat list, returning the
  // video's length in seconds.
  async stop(): Promise<number> {
    this.running = false;
    await this.loop;
    await Promise.all(this.writes);
    const end = performance.now();
    const lines = this.times.map((t, i) => {
      const next = this.times[i + 1] ?? end;
      return `file 'f${String(i).padStart(6, "0")}.jpg'\nduration ${((next - t) / 1000).toFixed(4)}`;
    });
    // The concat demuxer ignores the last duration unless the file repeats.
    lines.push(`file 'f${String(this.times.length - 1).padStart(6, "0")}.jpg'`);
    await Bun.write(join(framesDir, "frames.txt"), lines.join("\n") + "\n");
    return (end - this.times[0]) / 1000;
  }
}

// ─── Main ────────────────────────────────────────────────────────────────────

// backup writes text as a backup of the document at md, taken at the time at.
export async function backup(md: string, at: Date, text: string) {
  const pad = (n: number) => String(n).padStart(2, "0");
  const stamp =
    `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}T` +
    `${pad(at.getHours())}-${pad(at.getMinutes())}-${pad(at.getSeconds())}`;
  const name = md.split("/").pop()!;
  await Bun.write(join(md, "..", "backups", stamp, name), text);
}

// record runs the app with prepare's files, plays perform as the tour while
// recording it, and writes demo/<name>.mp4 and its soundtrack.
export async function record(
  name: string,
  prepare: (home: string, config: string) => Promise<void>,
  perform: (page: Page, d: Demo) => Promise<void>,
) {
  const video = join(outDir, `${name}.mp4`);
  const music = join(outDir, `${name}-soundtrack.wav`);
  await rm(framesDir, { recursive: true, force: true });
  await mkdir(framesDir, { recursive: true });

  const app = await startApp(prepare);
  const browser = await webkit.launch();
  let seconds: number;
  try {
    const context = await browser.newContext({ viewport, deviceScaleFactor });
    context.setDefaultTimeout(8000);
    const page = await context.newPage();
    page.on("pageerror", (e) => console.error(`  page error: ${e.message}`));
    await page.goto(app.url);
    await page.locator(".modal button", { hasText: "Blank Document" }).waitFor();
    const demo = new Demo(page);
    await demo.install();
    await demo.card(""); // a blank card hides the app until the title rises
    await page.waitForTimeout(1000);
    const recorder = new Recorder(page);
    recorder.start();
    try {
      await perform(page, demo);
    } catch (e) {
      // What the app said may explain a step that never finished.
      for (const t of await page.locator(".toast .text").allTextContents())
        console.error(`  toast: ${t}`);
      throw e;
    } finally {
      seconds = await recorder.stop();
    }
    console.log(`  recorded ${seconds.toFixed(1)}s`);
  } finally {
    await browser.close();
    await app.stop();
  }

  const run = async (cmd: string[]) => {
    const p = Bun.spawn(cmd, { stdout: "inherit", stderr: "inherit" });
    if ((await p.exited) !== 0) throw new Error(`${cmd[0]} failed`);
  };
  await run(["bun", join(import.meta.dirname, "demo-music.ts"), seconds.toFixed(2), music]);
  await run([
    "ffmpeg",
    "-hide_banner",
    "-loglevel",
    "error",
    "-y",
    "-f",
    "concat",
    "-safe",
    "0",
    "-i",
    join(framesDir, "frames.txt"),
    "-i",
    music,
    "-vf",
    "fps=30,format=yuv420p",
    "-c:v",
    "libx264",
    "-preset",
    "slow",
    "-crf",
    "18",
    "-tune",
    "animation",
    "-c:a",
    "aac",
    "-b:a",
    "192k",
    "-shortest",
    "-movflags",
    "+faststart",
    video,
  ]);
  await rm(framesDir, { recursive: true, force: true });
  console.log(`  → ${video.slice(root.length + 1)}`);
}
