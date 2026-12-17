import { join } from "node:path";
import { webkit } from "playwright";
import { startApp } from "./app";

const app = await startApp(async (home, config) => {
  const recent: string[] = [];
  for (let i = 1; i <= 12; i++) {
    const p = join(home, `Docs/Note ${i}.md`);
    await Bun.write(p, `hello ${i}\n`);
    recent.push(p);
  }
  await Bun.write(join(config, "state.json"), JSON.stringify({ recent }));
});
const browser = await webkit.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await page.goto(app.url);
  await page.locator(".modal").waitFor();
  console.log("start rows:", await page.locator(".modal li").count());
  console.log("more:", await page.locator(".modal .more").innerText());
  await page.locator(".modal .more").click();
  await page.locator(".modal h2", { hasText: "Find Recent Documents" }).waitFor();
  console.log("find rows:", await page.locator(".modal li").count());
  console.log("focused:", await page.evaluate(() => document.activeElement?.getAttribute("aria-label")));
  await page.keyboard.type("note 1");
  console.log("filtered:", await page.locator(".modal li b").allInnerTexts());
  await page.screenshot({ path: "/tmp/find-recent.png" });
  await page.keyboard.type("zz");
  console.log("empty msg:", await page.locator(".modal .empty").innerText());
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Enter");
  await page.locator(".modal").waitFor({ state: "detached" });
  console.log("opened title:", await page.title(), await page.locator(".cm-content").innerText());
  // Open Recent dialog: 8 rows + Show All
  await page.keyboard.press("Meta+Shift+O");
  await page.locator(".modal h2", { hasText: "Open Recent" }).waitFor();
  console.log("open recent rows:", await page.locator(".modal li").count(), await page.locator(".modal footer").innerText());
} finally {
  await browser.close();
  await app.stop();
}
