// The overview demo video: old and new features together, on a document
// already under way. Written to demo/peanut-writer-demo-v2.mp4 (see
// demo/README.md and demo-kit.ts):
//
//   mise run docs:demo                 # demo/peanut-writer-demo-v2.mp4
//   mise run docs:demo -- <name>       # demo/<name>.mp4, leaving that one be

import { join } from "node:path";
import type { Page } from "playwright";
import { backup, record, type Demo } from "./demo-kit";

const docName = "Peanut Field Guide";

const header = `---
title: A Field Guide to Peanuts
author: Peanut
date: December 2026
abstract: Where peanuts grow, which kinds we eat, and how a field becomes a jar of peanut butter.
---
`;

// The document's sections, in order; the backups hold the first few, as an
// afternoon's writing would leave them.
const sections = [
  `# Where Peanuts Grow

Peanuts are **legumes**, not nuts. They grow best in warm, sandy soil with a long frost-free season, which is why most of the world's crop comes from China, India, Nigeria and the southern United States. A peanut plant flowers above ground, then pushes its fertilized flowers down into the soil, where the pods ripen out of sight.

![A peanut field in late summer, rows of low green plants.](images/field.svg){#fig:field width=45%}

Farmers plant in spring, once the soil has warmed, and harvest about five months later. A field is dug up, turned over so the pods face the sun, and left to dry for a few days before the peanuts are picked from the vines. Because the plants fix their own nitrogen, peanuts leave the soil richer than they found it, and farmers often rotate them with cotton or corn.

The plants are short and bushy, rarely taller than a knee, with small yellow flowers that last a single morning. A healthy plant can set forty pods, each holding two seeds. Good drainage matters more than rich soil: pods left in wet ground rot or sprout before the harvest.
`,
  `# The Four Kinds

Nearly every peanut sold in a store is one of four market types. They differ in the size of their kernels, how many seeds sit in each pod, and how much oil they hold, and each has found its own use.

| Type     | Grown in   | Best for              |
| -------- | ---------- | --------------------- |
| Runner   | Georgia    | Peanut butter         |
| Virginia | Virginia   | Roasting in the shell |
| Spanish  | Oklahoma   | Candy and snacks      |
| Valencia | New Mexico | Boiled peanuts        |

Table: The four market types {#tbl:types}

Runners took over the market in the 1970s, when a new variety yielded far more than the others. Their even size roasts evenly, which suits peanut butter. Virginias are the largest, sold in the shell at ballparks. Spanish peanuts are small and red-skinned, rich in oil, and Valencias carry three or four sweet kernels to a pod.
`,
  `# From Field to Jar

Peanut butter is simple to make: roast the peanuts, blanch off their skins, and grind them. The rest is a matter of taste. Most brands add a little salt, sugar and stabilizer so the oil doesn't separate, while natural peanut butter is just peanuts and leaves the stirring to you.

Roasting brings out the flavor. Peanuts are heated to around 160 °C for forty minutes, then cooled quickly with air so they stop cooking. Blanching cracks the thin red skins, which are blown away, and splits each kernel in half to remove the bitter heart.

Grinding happens in two passes, first to a coarse meal and then to a smooth paste. The mill turns the peanuts warm and runny, and the butter is jarred while it's still warm, then cooled so it sets. A pound of peanut butter takes about 540 peanuts.
`,
  `# Eating Well

A handful of peanuts holds more protein than any true nut, along with fiber, vitamin E and healthy fats. They're cheap, keep for months, and fit sweet and savory dishes alike, from satay sauce to peanut brittle.

Peanut allergies are serious for some people, so recipes that use them should say so plainly. For everyone else, a spoonful of peanut butter is one of the simplest ways to keep going through a long afternoon of writing.
`,
];

// A peanut field in late summer, drawn as an SVG so it needs no files.
const field = `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="480" viewBox="0 0 640 480">
<rect width="640" height="480" fill="#DCEBF2"/>
<circle cx="510" cy="100" r="48" fill="#F2C14E"/>
<path d="M0 210C120 180 260 200 380 185C480 172 560 180 640 190V480H0Z" fill="#9DBB7E"/>
<path d="M0 250H640V480H0Z" fill="#B98A5E"/>
${Array.from({ length: 7 }, (_, r) => {
  const y = 262 + r * 32;
  const n = 7 + r;
  return Array.from({ length: n }, (_, i) => {
    const x = ((i + 0.5) * 640) / n + (r % 2) * 14;
    const s = 9 + r * 2.4;
    return `<ellipse cx="${x.toFixed(0)}" cy="${y}" rx="${(s * 1.4).toFixed(1)}" ry="${s.toFixed(1)}" fill="${r % 2 ? "#4F7A45" : "#5E8C50"}"/>`;
  }).join("");
}).join("\n")}
</svg>
`;

export async function prepare(home: string, config: string) {
  const dir = join(home, "Documents", `${docName}.peanut`);
  const md = join(dir, `${docName}.md`);
  const body = sections.join("\n");
  await Bun.write(md, header + "\n" + body);
  await Bun.write(join(dir, "images", "field.svg"), field);
  // The backups three days of writing would leave (the newest 4, and the last
  // of each day before), each a few paragraphs further along, so Word Stats
  // has a history to chart.
  const blocks = body.split("\n\n");
  const day = 24 * 60 * 60_000;
  const at = (daysAgo: number, hour: number) => {
    const t = new Date(Date.now() - daysAgo * day);
    t.setHours(hour, 12, 0, 0);
    return t;
  };
  const hour = 60 * 60_000;
  const history: [Date, number][] = [
    [at(3, 16), 0.12],
    [at(2, 17), 0.3],
    [at(1, 15), 0.45],
    [new Date(Date.now() - 4 * hour), 0.55],
    [new Date(Date.now() - 3 * hour), 0.68],
    [new Date(Date.now() - 2 * hour), 0.8],
    [new Date(Date.now() - hour), 0.92],
  ];
  for (const [when, part] of history)
    await backup(
      md,
      when,
      header + "\n" + blocks.slice(0, Math.round(part * blocks.length)).join("\n\n"),
    );
  await Bun.write(join(config, "state.json"), JSON.stringify({ recent: [md] }));
}

export async function perform(page: Page, d: Demo) {
  const tab = async (name: string) => {
    const t = page.locator("button.tab", { hasText: new RegExp(`^\\s*${name}\\s*$`) });
    // Clicking the open tab folds the ribbon away.
    if (!(await t.evaluate((b) => b.classList.contains("on")))) await d.click(t);
  };
  const ribbon = (label: string) => page.locator(".ribbon button", { hasText: label }).first();
  // The tooltip moves a hovered button's title to data-tip.
  const titled = (start: string, scope = "") =>
    page.locator(`${scope} button:is([title^="${start}"], [data-tip^="${start}"])`);
  const modal = page.locator(".modal");
  const outline = page.locator("nav.outline");
  const box = async (selector: string) => (await page.locator(selector).first().boundingBox())!;
  const editorEnd = async () => {
    await page.locator(".cm-content").focus();
    await page.keyboard.press("Meta+End");
  };
  const palette = async (query: string) => {
    await d.click(titled("Command Palette").first());
    await page.locator(".palette input").waitFor();
    await d.type(query, 0.8);
    await d.wait(800);
    await page.keyboard.press("Enter");
  };

  // Title card, with the document opened behind it.
  await d.card(`<img src="/peanut.svg" alt=""><h1>Peanut Writer</h1>
    <p>A lightweight, open-source, markdown-based writing tool that's fun &amp; user-friendly</p>
    <p class="small">Focus on content, easily adjust the style</p>`);
  await d.wait(1200);
  await page.locator(".modal button.open", { hasText: docName }).click();
  await modal.waitFor({ state: "detached" });
  await d.wait(2600);
  await d.hideCard();

  await d.caption(
    "Type on the left, see the page on the right",
    "The preview is the real typeset page — the same one your PDF will be.",
  );
  await d.click(page.locator(".cm-line").last());
  await editorEnd();
  await d.type(
    "\n# Growing Your Own\n\nA few plants in a sunny bed give a summer of boiled peanuts. Pick a variety that suits your season:\n\n",
  );
  await d.wait(1200);
  const pane = await box(".preview");
  await d.zoom({ x: pane.x, y: pane.y + 260, width: pane.width, height: 330 }, 2);
  await d.wait(2000);
  await d.zoom();

  const rows = [
    ["Variety", "Days to harvest", "Best for"],
    ["Valencia", "95", "Boiled peanuts"],
    ["Spanish", "110", "Candy and snacks"],
    ["Runner", "140", "Peanut butter"],
    ["Virginia", "150", "Roasting in the shell"],
  ];
  await d.caption(
    "Already in a spreadsheet? Paste it",
    "Copy cells from Excel, Numbers or Google Sheets — Paste Table turns them into a numbered table.",
  );
  await tab("Insert");
  await d.click(ribbon("Paste Table"));
  await modal.waitFor();
  await d.wait(400);
  await d.sheet("Garden plan — Google Sheets", rows);
  await d.selectCells(rows.length - 1, rows[0].length - 1);
  await d.keys("⌘", "C");
  await page.evaluate(() => document.getElementById("demo-sheet")!.classList.add("copied"));
  await d.wait(900);
  await d.sheet("");
  await d.click(modal.locator("textarea"), 600);
  await d.keys("⌘", "V");
  await page.keyboard.insertText(rows.map((r) => r.join("\t")).join("\n"));
  await d.wait(1500);
  await d.click(modal.locator("button[type=submit]"));
  await modal.locator(`[data-cell="${rows.length - 2}:2"]`).waitFor();
  await d.wait(700);
  await d.click(modal.locator("#caption"), 500);
  await d.type("Varieties for a home garden", 1.4);
  await d.wait(600);
  await d.click(modal.locator("button[type=submit]"));
  await d.wait(1600);

  await d.caption(
    "Cross-references keep up",
    "Type @ to refer to any figure, table or equation. Move it, and the number follows.",
  );
  await editorEnd();
  await d.type("\nShort seasons call for Valencias (see @", 1.2);
  await page.locator(".cm-tooltip-autocomplete").waitFor();
  await d.wait(900);
  await d.type("tbl:var", 0.8);
  await d.wait(700);
  await page.keyboard.press("Enter");
  await d.type("). To guess a bed's harvest, multiply plants, pods and pod weight:\n\n", 1.2);
  await d.wait(900);

  await d.caption(
    "Write math in LaTeX",
    "A live preview as you type. Named equations are numbered, too.",
  );
  await d.click(ribbon("Equation"));
  await modal.waitFor();
  await d.wait(300);
  await d.type("Y = n \\cdot p \\cdot \\bar{w}", 1.1);
  await d.wait(500);
  await d.click(modal.locator("label.field", { hasText: "Reference name" }).locator("input"), 500);
  await d.type("eq:yield", 1.4);
  await d.wait(900);
  await d.click(modal.locator("button[type=submit]"));
  await d.wait(1500);

  await d.caption(
    "Type / to insert anything",
    "Pictures, tables, equations, footnotes, page breaks, callouts — keep typing to narrow the list.",
  );
  await editorEnd();
  await d.type("\n");
  await d.type("/", 1);
  await d.wait(1400);
  await d.type("tip", 0.6);
  await d.wait(900);
  await page.keyboard.press("Enter");
  await d.wait(500);
  await d.type("Plant after the last frost, once the soil is warm to the touch.", 1.2);
  await d.wait(500);
  await d.click(page.locator(".pw-callout-title").last(), 600);
  await d.type("When to plant", 1.2);
  await d.wait(2200);

  await d.caption(
    "Frame a figure and wrap text around it",
    "A line, rounded frame or drop shadow, and text flowing beside it, in the PDF, Word file and web page.",
  );
  await d.click(outline.getByText("Where Peanuts Grow", { exact: true }), 700);
  await d.wait(1400);
  await d.click(page.locator(".pw-figure button", { hasText: "Edit figure" }));
  await modal.waitFor();
  await d.wait(700);
  await d.click(modal.locator('button[title="Position: right"]'), 600);
  await d.wait(300);
  await d.click(modal.locator("label.check.wrap"), 500);
  await d.wait(400);
  await d.click(modal.locator("select"), 600);
  await modal.locator("select").selectOption({ label: "Shadow" });
  await d.wait(1300);
  await d.click(modal.locator("button[type=submit]"), 700);
  await modal.waitFor({ state: "detached" });
  await d.wait(2600);
  await d.zoom({ x: pane.x, y: pane.y + 120, width: pane.width, height: 390 }, 1.8);
  await d.wait(2600);
  await d.zoom();

  await d.caption(
    "Focus on one section",
    "Focus on Section dims the rest, ⇧⌘] steps to the next one, and the status bar counts its words.",
  );
  await d.click(outline.locator(".focus"), 700);
  await d.wait(1200);
  // ⇧⌘] works with the outline focused.
  await d.click(outline.getByText("Where Peanuts Grow", { exact: true }), 600);
  await d.wait(900);
  for (let i = 0; i < 2; i++) {
    await d.keys("⇧", "⌘", "]");
    await page.keyboard.press("Shift+Meta+BracketRight");
    await d.wait(1800);
  }
  await d.point(page.locator("footer.status").getByText("in section"), 800);
  await d.wait(1600);
  await d.click(outline.locator(".focus"), 700);
  await d.wait(900);

  await d.caption(
    "Pick a look — over twenty templates",
    "Design → See More, sorted by tag. Illustrated templates bring their own artwork; your words stay the same.",
  );
  await tab("Design");
  await d.click(ribbon("See More"));
  await modal.locator(".tags").waitFor();
  await d.wait(1200);
  for (const name of ["Academic", "Report"]) {
    await d.click(modal.locator(".pick", { hasText: name }), 550);
    await page.waitForFunction(() => !document.querySelector(".modal .pages.busy"));
    await d.wait(1500);
  }
  await d.click(modal.locator(".tags .tag", { hasText: "Illustrated" }), 600);
  await d.wait(800);
  for (const name of ["Field Guide", "Wayfinder", "Bicycle", "Pelagic"]) {
    await d.click(modal.locator(".pick", { hasText: name }), 550);
    await page.waitForFunction(() => !document.querySelector(".modal .pages.busy"));
    await d.wait(1600);
  }
  await d.click(modal.locator("button[type=submit]"), 700);
  await modal.waitFor({ state: "detached" });
  await d.wait(1000);

  await d.caption(
    "Make it yours in Template Studio",
    "Click anything on the page to style it, or set the columns and margins. Save it as a template to reuse.",
  );
  await d.click(ribbon("Template Studio"));
  const studio = page.locator("section.studio");
  await studio.waitFor();
  await page.evaluate(() => document.querySelector(".preview")!.scrollTo({ top: 0 }));
  await d.wait(1800);
  const row = (label: string) =>
    studio
      .locator(".row", {
        has: page.locator(":scope > :first-child", { hasText: new RegExp(`^${label}$`) }),
      })
      .first();
  await d.click(row("Columns").locator("button", { hasText: "2" }), 700);
  await d.wait(2400);
  // The first heading, top left of the columns under Pelagic's title block
  // (the page is drawn as a picture, so it has no element to find).
  const p = await box(".preview .page");
  await d.click({ x: p.x + p.width * 0.26, y: p.y + p.width * 0.53 }, 700);
  await d.wait(1600);
  if (!(await studio.getByText("Every level 1 heading").count())) {
    console.error("  the heading click missed; picking Headings instead");
    await d.click(studio.locator("nav.rail button", { hasText: "Headings" }), 500);
  }
  await d.click(row("Color").locator(".hex input"), 700);
  await page.keyboard.press("Meta+A");
  await d.type("D4552B", 1);
  await page.keyboard.press("Enter");
  await d.wait(2400);
  await d.click(studio.locator("button", { hasText: /^\s*Done\s*$/ }), 700);
  await d.wait(1500);

  await d.caption(
    "Versions and backups keep themselves",
    "Name a version to come back to. It saves as you type and backs up every few minutes.",
  );
  await tab("Versions");
  await d.wait(600);
  await d.click(ribbon("New Version"));
  const naming = page.locator(".name-version");
  await naming.locator("input").waitFor();
  await d.type("Ready for review", 1.4);
  await d.wait(400);
  await d.click(naming.locator("button[type=submit]"), 500);
  await naming.waitFor({ state: "detached", timeout: 60_000 });
  await d.wait(1000);
  await d.point(page.locator(".ribbon button.card", { hasText: "Ready for review" }), 600);
  await d.wait(1200);
  const backups = titled("Backup", ".ribbon");
  for (let i = 0; i < Math.min(3, await backups.count()); i++) await d.point(backups.nth(i), 450);
  await d.wait(900);

  await d.caption(
    "Watch your document grow",
    "Word Stats: words per section with their trend, growth across backups, and a word cloud.",
  );
  await d.click(ribbon("Word Stats"));
  await modal.waitFor();
  await d.wait(2400);
  for (const name of ["History", "Word Cloud"]) {
    await d.click(modal.locator("button", { hasText: name }).first(), 650);
    await d.wait(name === "History" ? 2800 : 3400);
  }
  await d.click(modal.locator("button", { hasText: "Done" }), 650);
  await d.wait(800);

  await d.caption(
    "It's plain Markdown underneath",
    "View → Markdown (⌘/) shows the text your file holds — readable in any app, for decades.",
  );
  await tab("View");
  await d.click(ribbon("Markdown"));
  await d.wait(1500);
  await d.point({ x: 560, y: 520 }, 600);
  await page.mouse.wheel(0, 420);
  await d.wait(2200);
  await d.click(ribbon("Markdown"));
  await d.wait(600);

  await d.caption(
    "Export to PDF, Word or a web page",
    "One click. Or Sync files keeps fresh copies in a peanOUT folder.",
  );
  await d.click(page.locator("button.btn.primary", { hasText: "Export" }));
  const menu = page.locator(".menu button");
  for (let i = 0; i < 3; i++) await d.point(menu.nth(i), 450);
  await d.wait(900);
  await d.point(page.locator("button", { hasText: "Sync files" }).first(), 600);
  await page.keyboard.press("Escape");
  await d.wait(1000);

  await d.caption(
    "Easy on the eyes after dark",
    "Appearance: Dark, from the command palette (⇧⌘P). Your pages stay white paper.",
  );
  await palette("appearance dark");
  await d.wait(2600);

  await d.caption(
    "Peanut, your writing buddy",
    "Click him for a pep talk, or open Peanut: Controller to pick his next trick.",
  );
  // He's drawn in 3D: click his body, a little above the middle of his stage.
  const b = await box(".buddy .stage");
  const buddy = { x: b.x - 200, y: b.y - 30, width: b.width + 400, height: b.height + 100 };
  // He picks a cheer at random; with Math.random at 0 it's "You can do it!".
  await page.evaluate(() =>
    addEventListener(
      "pointerdown",
      () => {
        const random = Math.random;
        Math.random = () => 0;
        setTimeout(() => (Math.random = random));
      },
      { capture: true, once: true },
    ),
  );
  await d.click({ x: b.x + b.width / 2, y: b.y + b.height * 0.4 }, 800);
  await page.locator(".buddy .speech").waitFor({ state: "attached" });
  await d.zoom({ x: b.x - 330, y: b.y - 50, width: b.width + 660, height: b.height + 120 }, 2.6);
  await d.wait(1900);
  await d.zoom();
  await palette("peanut controller");
  const pad = page.locator(".pad");
  await pad.waitFor();
  await d.wait(900);
  // Zoomed in first so the whole trick shows; the controller lives outside
  // #app, so it stays put to click.
  await d.zoom(buddy, 3);
  await d.click(pad.locator("li", { hasText: "Jump for joy" }), 700);
  await d.wait(4200);
  await d.zoom();
  await d.hideCaption();

  await d.card(`<img src="/peanut.svg" alt=""><h1>Peanut Writer</h1>
    <p>Free for macOS</p>
    <p class="small"><code>brew install --cask dustinmichels/tap/peanut-writer</code><br>
    dustinmichels.github.io/peanut-writer</p>`);
  await d.wait(5500);
}

if (import.meta.main) await record(process.argv[2] ?? "peanut-writer-demo-v2", prepare, perform);
