// Measures how the app feels on long documents: opening, typing, scrolling.
//
//   mise run perf                 every document
//   mise run perf -- guide100     only the named ones
//   PEANUT_SERVER=… mise run perf another build of the server-mode app
//
// Runs the server-mode app (see app.ts) in headless WebKit, the engine the
// macOS app draws with, on long documents made by repeating the welcome guide.
// Frame times come from a requestAnimationFrame loop in the page; a key's
// latency is from its keydown to the frame after it was drawn; the preview's
// from the last key of a word to a page image changing.

import { cp } from "node:fs/promises";
import { join } from "node:path";
import { webkit, type Page } from "playwright";
import { root, settle, startApp } from "./app";

const guide = await Bun.file(join(root, "starter/welcome.md")).text();

// copies repeats the welcome guide n times, as one document, each copy's
// labels and notes its own, with the notes at the end where the editor keeps
// them (elsewhere, the first edit moves them all).
function copies(n: number): string {
  const end = guide.indexOf("\n---\n", 4) + 5;
  const parts = [guide.slice(0, end)];
  const notes: string[] = [];
  for (let k = 1; k <= n; k++)
    parts.push(
      guide
        .slice(end)
        .replace(/((?:fig|tbl|eq):[A-Za-z0-9_-]+)/g, `$1-${k}`)
        .replace(/\[\^(\w+)\]/g, `[^$1x${k}]`)
        .replace(/^\[\^\w+\]:.*\n*/gm, (note) => (notes.push(note.trim()), "")),
    );
  return parts.join("\n") + "\n" + notes.join("\n\n") + "\n";
}

const docs: Record<string, number> = { guide10: 10, guide40: 40, guide100: 100 };
const only = process.argv.slice(2);
const chosen = Object.entries(docs).filter(([name]) => !only.length || only.includes(name));

type Stats = { n: number; p50: number; p95: number; max: number; over50: number };
function stats(xs: number[]): Stats {
  const s = [...xs].sort((a, b) => a - b);
  const q = (p: number) => s[Math.min(s.length - 1, Math.floor(p * s.length))] ?? 0;
  const r = (x: number) => Math.round(x * 10) / 10;
  return {
    n: s.length,
    p50: r(q(0.5)),
    p95: r(q(0.95)),
    max: r(s.at(-1) ?? 0),
    over50: s.filter((x) => x > 50).length,
  };
}

// What the page records (see probe).
type Probe = { frames: number[]; keys: number[]; keyAt: number[]; pageAt: number[] };
declare global {
  interface Window {
    probe: Probe;
  }
}
const probed = (page: Page) => page.evaluate(() => window.probe);

// probe installs the page's frame clock, key timer and page-image watcher
// before the app loads.
function probe() {
  const p: Probe = { frames: [], keys: [], keyAt: [], pageAt: [] };
  window.probe = p;
  const loop = (t: number) => {
    p.frames.push(t);
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);
  document.addEventListener(
    "keydown",
    () => {
      const t0 = performance.now();
      p.keyAt.push(t0);
      requestAnimationFrame(() => setTimeout(() => p.keys.push(performance.now() - t0)));
    },
    true,
  );
  addEventListener("DOMContentLoaded", () =>
    new MutationObserver(() => p.pageAt.push(performance.now())).observe(document.body, {
      subtree: true,
      attributeFilter: ["src"],
    }),
  );
}

const gaps = async (page: Page, from: number) => {
  const f = (await probed(page)).frames;
  const out: number[] = [];
  for (let i = 1; i < f.length; i++) if (f[i] >= from) out.push(f[i] - f[i - 1]);
  return out;
};
const now = (page: Page) => page.evaluate(() => performance.now());

// scroll moves a scroller at speed px/s for ms, one step a frame, as a fast
// trackpad fling does. It counts the frames where it didn't land where it was
// put (the content's height changed under it: a visible jump), and the
// heights the content had (each change moves the scrollbar).
async function scroll(page: Page, selector: string, speed: number, ms: number) {
  return page.evaluate(
    async ([selector, speed, ms]) => {
      const el = document.querySelector<HTMLElement>(selector)!;
      el.scrollTop = 0;
      const frames: number[] = [];
      const heights = new Set<number>();
      let jumps = 0;
      let want = 0;
      let start = 0;
      let last = 0;
      const { promise, resolve } = Promise.withResolvers<void>();
      const step = (t: number) => {
        if (!start) start = last = t;
        else {
          frames.push(t - last);
          if (Math.abs(el.scrollTop - want) > 2 && want < el.scrollHeight - el.clientHeight)
            jumps++;
          last = t;
        }
        heights.add(el.scrollHeight);
        if (t - start > ms) return resolve();
        want = Math.round(((t - start) / 1000) * speed);
        el.scrollTop = want;
        requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
      await promise;
      return { frames, jumps, heights: heights.size };
    },
    [selector, speed, ms] as const,
  );
}

const words = "The quick brown fox jumps over the lazy dog and then naps in the sun".split(" ");

for (const [name, n] of chosen) {
  const text = copies(n);
  const app = await startApp(async (home, config) => {
    await cp(join(root, "starter/images"), join(home, "Docs/images"), { recursive: true });
    const path = join(home, `Docs/${name}.md`);
    await Bun.write(path, text);
    await Bun.write(
      join(config, "settings.json"),
      JSON.stringify({ author: "Peanut", recent: [path] }),
    );
  });
  const browser = await webkit.launch();
  const r: Record<string, unknown> = { kb: Math.round(text.length / 1024) };
  try {
    const page = await (
      await browser.newContext({ viewport: { width: 1440, height: 900 } })
    ).newPage();
    page.on("pageerror", (e) => console.error("pageerror", e.message));
    await page.addInitScript(probe);
    await page.goto(app.url);
    await page.locator(".modal button.open").first().waitFor();
    await page.waitForTimeout(500);

    // Opening: to the editor showing it, to the first of its pages drawn.
    let t0 = await now(page);
    await page.locator(".modal button.open").first().click();
    await page.waitForFunction(() =>
      document.querySelector(".cm-content")?.textContent?.includes("Writing"),
    );
    const shown = (await now(page)) - t0;
    // Past the start dialog's blank page: the document's are many.
    await page.waitForFunction(
      () => {
        const imgs = [...document.querySelectorAll<HTMLImageElement>(".preview .page img")];
        return (
          document.querySelectorAll(".preview .page").length > 1 &&
          imgs.length &&
          imgs.every((i) => i.complete)
        );
      },
      null,
      { timeout: 120_000 },
    );
    const firstPage = (await now(page)) - t0;
    r.open = {
      shownMs: Math.round(shown),
      firstPageMs: Math.round(firstPage),
      frames: stats(await gaps(page, t0)),
    };
    await settle(page);
    r.pages = await page.locator(".preview .page").count();

    // Typing at the end of a paragraph halfway down, word by word (12 keys a
    // second, a short pause after each word), the preview rendering behind.
    const ed = page.locator(".cm-scroller");
    await ed.evaluate((el) => (el.scrollTop = el.scrollHeight / 2));
    await page.waitForTimeout(400);
    const line = page.locator(".cm-line", { hasText: "Paragraphs are separated" }).first();
    for (let i = 0; i < 60 && !(await line.count()); i++) {
      await ed.evaluate((el) => (el.scrollTop += el.clientHeight / 2));
      await page.waitForTimeout(100);
    }
    await line.click();
    await page.keyboard.press("End");
    await page.waitForTimeout(1500);
    await page.evaluate(() => {
      const p = window.probe;
      p.keys = [];
      p.keyAt = [];
      p.pageAt = [];
    });
    t0 = await now(page);
    for (const w of words) {
      await page.keyboard.type(` ${w}`, { delay: 80 });
      await page.waitForTimeout(250);
    }
    await page.waitForTimeout(3000);
    const p = await probed(page);
    // Each word's last key to the next page image change, if before the next
    // word. The preview holds new pages back while typing (typingPause), so
    // that change can be an earlier word's: finalMs, the last key to the
    // preview's last change, is the one that is surely its own.
    const preview: number[] = [];
    let k = 0;
    for (const w of words) {
      k += w.length + 1;
      const at = p.keyAt[k - 1];
      const shownAt = p.pageAt.find((t) => t > at);
      if (shownAt !== undefined) preview.push(shownAt - at);
    }
    const lastKey = p.keyAt[p.keyAt.length - 1];
    r.typing = {
      keyMs: stats(p.keys),
      frames: stats(await gaps(page, t0)),
      previewMs: stats(preview),
      finalMs: Math.round(Math.max(...p.pageAt) - lastKey),
    };

    // Scrolling each pane fast from the top.
    for (const [pane, sel] of [
      ["editorScroll", ".cm-scroller"],
      ["previewScroll", ".preview"],
    ] as const) {
      await page.waitForTimeout(1000);
      const s = await scroll(page, sel, 4000, 4000);
      r[pane] = { frames: stats(s.frames), jumps: s.jumps, heights: s.heights };
    }
  } finally {
    await browser.close();
    await app.stop();
  }
  console.log(name, JSON.stringify(r));
}
