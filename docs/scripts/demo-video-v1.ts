// The first demo video's tour, written to demo/peanut-writer-demo.mp4 (see
// demo/README.md and demo-kit.ts):
//
//   mise run docs:demo:v1              # demo/peanut-writer-demo.mp4
//   mise run docs:demo:v1 -- <name>    # demo/<name>.mp4, leaving that one be

import { join } from "node:path";
import type { Page, Route } from "playwright";
import { backup, record, type Demo, type Rect } from "./demo-kit";

// The tour's document: saved, empty, before the recording, so it has a file
// for versions and backups, with the backups an afternoon's writing would leave.
const docName = "Peanut Field Guide";

async function prepare(home: string, config: string) {
  const md = join(home, "Documents", `${docName}.peanut`, `${docName}.md`);
  await Bun.write(md, "");
  const drafts = ["# Peanuts\n", "# Peanuts\n\nNotes for the guide.\n", "# Why Peanuts Matter\n"];
  for (const [i, text] of drafts.entries())
    await backup(md, new Date(Date.now() - (drafts.length - i) * 37 * 60_000), text);
  await Bun.write(join(config, "state.json"), JSON.stringify({ recent: [md] }));
}

async function perform(page: Page, d: Demo) {
  const tab = async (name: string) => {
    const t = page.locator("button.tab", { hasText: new RegExp(`^\\s*${name}\\s*$`) });
    // Clicking the open tab folds the ribbon away.
    if (!(await t.evaluate((b) => b.classList.contains("on")))) await d.click(t);
  };
  const ribbon = (label: string) => page.locator(".ribbon button", { hasText: label }).first();
  const modal = page.locator(".modal");
  const field = (label: string) =>
    modal.locator("label.field", { hasText: label }).locator("input, textarea").first();
  const preview = page.locator(".preview");
  const previewTop = async (height: number): Promise<Rect> => {
    const page1 = (await preview.locator(".page").first().boundingBox())!;
    return { x: page1.x, y: page1.y, width: page1.width, height };
  };
  const editorEnd = async () => {
    await page.locator(".cm-content").focus();
    await page.keyboard.press("Meta+ArrowDown");
  };

  // Saving fills in the title, author and date a document lacks (fillProperties
  // in service.go). Until the header step gives them, saves hand the editor
  // back what it sent, so the page starts bare; the file still gets them.
  const saveID = 925905422; // DocService.Save, in frontend/bindings
  const keepBare = async (route: Route) => {
    const call = route.request().postDataJSON()?.args;
    if (call?.methodID !== saveID) return route.continue();
    const response = await route.fetch();
    const info = await response.json();
    await route.fulfill({ response, json: { ...info, content: call.args[0] } });
  };
  await page.route("**/wails/runtime", keepBare);

  // Title card, with the document opened behind it.
  await d.card(`<img src="/peanut.svg" alt=""><h1>Peanut Writer</h1>
    <p>A lightweight, open-source, markdown-based writing tool that's fun &amp; user-friendly</p>
    <p class="small">Focus on content, easily adjust the style</p>`);
  await d.wait(1200);
  await page.locator(".modal button.open", { hasText: docName }).click();
  await modal.waitFor({ state: "detached" });
  await d.wait(2400);
  await d.hideCard();

  await d.caption(
    "Type on the left, see the page on the right",
    "The preview is the real typeset page — the same one your PDF will be.",
  );
  await d.click(page.locator(".cm-line").last());
  await editorEnd();
  await d.type(
    "# Why Peanuts Matter\n\nPeanuts are **legumes**, not nuts. They flower above ground, then bury their pods in the soil to ripen.\n\n",
  );
  await d.wait(1200);
  await d.zoom(await previewTop(170), 2.2);
  await d.wait(1800);
  await d.zoom();

  await d.caption(
    "Stuck? Click Peanut for a pep talk",
    "Your writing buddy sits by the ribbon tabs and cheers you on whenever you ask.",
  );
  // He's drawn in 3D: click his body, a little above the middle of his stage.
  const stage = page.locator(".buddy .stage");
  const b = (await stage.boundingBox())!;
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
  await editorEnd();
  await d.type("## Varieties\n\n", 1.2);
  await d.wait(400);

  await d.caption(
    "Insert a table — it numbers itself",
    "Pick a size and fill in the cells. A caption makes it Table 1.",
  );
  await tab("Insert");
  await d.click(ribbon("Table"));
  const cell = (c: number, r: number) => page.locator(".popover .grid span").nth(r * 8 + c);
  for (const [c, r] of [
    [0, 0],
    [1, 1],
    [2, 2],
    [2, 4],
  ])
    await d.point(cell(c, r), 140);
  await d.click(cell(2, 4), 150);
  await modal.waitFor();
  await d.wait(400);
  await d.click(modal.locator('[data-cell="-1:0"]'), 450);
  // Header cells start as "Column 1", "Column 2"…: select it so typing replaces it.
  for (const [i, text] of ["Variety", "Grown in"].entries()) {
    if (i) await page.keyboard.press("Tab");
    await page.keyboard.press("Meta+A");
    await d.type(text, 1.6);
  }
  await d.wait(300);

  const rows = [
    ["Variety", "Grown in", "Best for"],
    ["Runner", "Georgia", "Peanut butter"],
    ["Virginia", "Virginia", "Roasting in the shell"],
    ["Spanish", "Oklahoma", "Candy and snacks"],
    ["Valencia", "New Mexico", "Boiled peanuts"],
  ];
  await d.caption(
    "Already in a spreadsheet? Paste it",
    "Copy cells from Excel, Numbers or Google Sheets — Paste Table turns them into a table.",
  );
  await d.click(modal.locator("button", { hasText: "Cancel" }), 600);
  await d.wait(300);
  await d.click(ribbon("Paste Table"));
  await modal.waitFor();
  await d.wait(400);
  await d.sheet("Peanut varieties — Google Sheets", rows);
  await d.selectCells(rows.length - 1, rows[0].length - 1);
  await d.keys("⌘", "C");
  await page.evaluate(() => document.getElementById("demo-sheet")!.classList.add("copied"));
  await d.wait(900);
  await d.sheet("");
  await d.click(modal.locator("textarea"), 600);
  await d.keys("⌘", "V");
  await page.keyboard.insertText(rows.map((r) => r.join("\t")).join("\n"));
  await d.wait(1600);
  await d.click(modal.locator("button[type=submit]"));
  await modal.locator('[data-cell="3:2"]').waitFor();
  await d.wait(700);
  await d.click(field("Caption"), 500);
  await d.type("Peanut varieties", 1.4);
  await d.wait(600);
  await d.click(modal.locator("button[type=submit]"));
  await d.wait(1600);

  await d.caption(
    "Cross-references keep up",
    "Type @ to refer to any figure, table or equation. Move it, and the number follows.",
  );
  await editorEnd();
  await d.type("\n\nMost peanut butter starts as Runners (see @", 1.2);
  await page.locator(".cm-tooltip-autocomplete").waitFor();
  await d.wait(1100);
  await page.keyboard.press("Enter");
  await d.type(").\n\n", 1.2);
  await d.wait(1200);

  await d.caption(
    "Write math in LaTeX",
    "A live preview as you type. Named equations are numbered, too.",
  );
  await d.click(ribbon("Equation"));
  await modal.waitFor();
  await d.wait(300);
  await d.type("Y = \\frac{n \\cdot \\bar{w}}{A}", 1.1);
  await d.wait(500);
  await d.click(field("Reference name"), 500);
  await d.type("eq:yield", 1.4);
  await d.wait(900);
  await d.click(modal.locator("button[type=submit]"));
  await d.wait(1500);

  await d.caption(
    "Add a title, author and abstract",
    "Each template lays out the title block its own way.",
  );
  await d.click(page.locator(".pw-props-edit"));
  await modal.waitFor();
  await d.click(field("Title"), 500);
  await d.type("A Field Guide to Peanuts", 1.4);
  await d.click(field("Author"), 450);
  await d.type("Peanut", 1.6);
  await d.click(field("Abstract"), 450);
  await d.type("Where peanuts grow, which kinds we eat, and how much a field yields.", 2);
  await d.wait(500);
  // From here saves fill in what's missing (the date) as they would.
  await page.unroute("**/wails/runtime", keepBare);
  await d.click(modal.locator("button[type=submit]"));
  await d.wait(2600);
  await d.zoom(await previewTop(300), 2);
  await d.wait(2200);
  await d.zoom();

  await d.caption(
    "Find any command in the palette",
    "⇧⌘P — here, Lorem Ipsum fills the page with sample figures and tables.",
  );
  await d.click(
    page.locator('button:is([title^="Command Palette"], [data-tip^="Command Palette"])'),
  );
  await page.locator(".palette input").waitFor();
  await d.type("lorem", 0.8);
  await d.wait(700);
  await page.keyboard.press("Enter");
  await d.wait(2200);
  // Back to the top, where the title block is.
  await page.locator(".cm-content").focus();
  await page.keyboard.press("Meta+ArrowUp");
  await d.wait(600);
  await page.evaluate(() =>
    document.querySelector(".cm-scroller")!.scrollTo({ top: 0, behavior: "smooth" }),
  );
  await d.wait(1200);

  await d.caption(
    "Pick a look on the Design tab",
    "A dozen templates, from a Word-like report to a LaTeX-style article. Your words stay the same.",
  );
  await tab("Design");
  await d.wait(900);
  for (const name of ["Academic", "Report", "Elegant", "Peanut", "Classic"]) {
    await d.click(ribbon(name), 650);
    await d.wait(name === "Classic" ? 1200 : 1900);
  }

  await d.caption(
    "Name a version to come back to",
    "New Version keeps the document as it is now, with Word and PDF copies beside it.",
  );
  await tab("Versions");
  await d.wait(800);
  await d.click(ribbon("New Version"));
  const naming = page.locator(".name-version");
  await naming.locator("input").waitFor();
  await d.type("First full draft", 1.4);
  await d.wait(400);
  await d.click(naming.locator("button[type=submit]"), 500);
  await naming.waitFor({ state: "detached", timeout: 60_000 });
  await d.wait(1200);
  await d.point(page.locator(".ribbon button.card", { hasText: "First full draft" }), 600);
  await d.wait(1800);

  await d.caption(
    "Backups keep themselves",
    "It saves as you type and backs up every few minutes. Open any backup to go back.",
  );
  const backups = page.locator('.ribbon button.card[title="Open this backup"]');
  for (let i = 0; i < Math.min(3, await backups.count()); i++) await d.point(backups.nth(i), 500);
  await d.wait(900);
  await d.click(ribbon("All Versions"));
  await d.wait(1200);
  const listed = page.locator(".versions li");
  for (let i = 0; i < Math.min(4, await listed.count()); i++) await d.point(listed.nth(i), 450);
  await d.wait(1500);
  await d.click(ribbon("All Versions"));
  await d.wait(600);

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
  await d.wait(1200);
  await d.hideCaption();

  await d.card(`<img src="/peanut.svg" alt=""><h1>Peanut Writer</h1>
    <p>Free for macOS</p>
    <p class="small"><code>brew install --cask dustinmichels/tap/peanut-writer</code><br>
    dustinmichels.github.io/peanut-writer</p>`);
  await d.wait(5500);
}

await record(process.argv[2] ?? "peanut-writer-demo", prepare, perform);
