import { expect, test } from "bun:test";
import {
  clampAdjustment,
  dragAdjustment,
  refreshSelection,
  regionAt,
  sectionForRegion,
  type ThemeRegion,
} from "./theme-inspector";

const paragraph: ThemeRegion = { kind: "text", level: 0, line: 12, x: 72, y: 100, w: 400, h: 60 };

test("pointer inspection picks the smallest overlapping style, independent of region order", () => {
  const link = { ...paragraph, kind: "link", x: 90, y: 110, w: 60, h: 12 };
  const empty = { ...link, w: 0 };
  expect(regionAt([paragraph, link, empty], 100, 115)).toBe(link);
  expect(regionAt([link, paragraph], 100, 115)).toBe(link);
  expect(regionAt([paragraph, link], 200, 120)).toBe(paragraph);
  expect(regionAt([paragraph, link], 10, 10)).toBeNull();
  expect(sectionForRegion(link)).toBe("links");
});

test("margin drags use document points at every zoom and snap in inches", () => {
  for (const zoom of [0.3, 0.75, 1, 2]) {
    const scale = (96 / 72) * zoom;
    expect(dragAdjustment("marginLeft", 1, 36 * scale, scale)).toBe(1.5);
    expect(dragAdjustment("marginRight", 1, -18 * scale, scale)).toBe(0.75);
    expect(dragAdjustment("marginTop", 1, 1000 * scale, scale)).toBe(3);
    expect(dragAdjustment("marginBottom", 1, -1000 * scale, scale)).toBe(0.25);
  }
  expect(clampAdjustment("marginLeft", 1.129)).toBe(1.15);
  expect(clampAdjustment("marginLeft", 0.251)).toBe(0.25);
});

test("spacing drags stay in points and match Studio bounds", () => {
  const scale = (96 / 72) * 0.6;
  expect(dragAdjustment("spaceAbove", 12, 8 * scale, scale)).toBe(20);
  expect(dragAdjustment("spaceBelow", 12, -20 * scale, scale)).toBe(0);
  expect(dragAdjustment("spaceAbove", 12, 1000, scale)).toBe(96);
  expect(dragAdjustment("spaceBelow", 12, 1000, scale)).toBe(96);
  expect(dragAdjustment("titleSpaceBelow", 12, 1000, scale)).toBe(144);
  expect(dragAdjustment("paragraphSpacing", 12, 1000, scale)).toBe(48);
  expect(dragAdjustment("paragraphSpacing", 12, 0.6 * scale, scale)).toBe(13);
});

test("selection follows its same-source occurrence across reflow and fresh geometry", () => {
  const first = { ...paragraph, h: 20 };
  const second = { ...paragraph, y: 140, h: 20 };
  const before = [{ regions: [first, second] }];
  const movedFirst = { ...first, y: 120 };
  const movedSecond = { ...second, y: 72 };
  const after = [{ regions: [movedFirst] }, { regions: [movedSecond] }];
  expect(refreshSelection({ page: 0, region: second }, before, after)).toEqual({
    page: 1,
    region: movedSecond,
  });
  // A parent may clone a selection rather than retain the original object.
  expect(refreshSelection({ page: 0, region: { ...second } }, before, after)).toEqual({
    page: 1,
    region: movedSecond,
  });
  expect(
    refreshSelection({ page: 0, region: second }, before, [{ regions: [movedFirst] }]),
  ).toBeNull();
});

test("selection distinguishes different heading levels on the same source line", () => {
  const heading = { ...paragraph, kind: "heading", level: 2 };
  const wrongLevel = { ...heading, level: 1 };
  const moved = { ...heading, y: 200 };
  expect(
    refreshSelection(
      { page: 0, region: heading },
      [{ regions: [heading] }],
      [{ regions: [wrongLevel, moved] }],
    ),
  ).toEqual({ page: 0, region: moved });
});
