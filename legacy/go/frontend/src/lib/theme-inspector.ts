export interface ThemeRegion {
  kind: string;
  level: number;
  line: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

// The settings a template that draws itself reads (its template.json's
// "studio"), a heading level's as "headings.<key>"; undefined for a theme
// Studio draws, which reads them all.
export function studioReads(studio?: { [key: string]: unknown } | null): Set<string> | undefined {
  if (!studio) return undefined;
  const keys = new Set(Object.keys(studio));
  const first: unknown = Array.isArray(studio.headings) ? studio.headings[0] : undefined;
  if (first && typeof first === "object")
    for (const k of Object.keys(first)) keys.add(`headings.${k}`);
  return keys;
}

// Whether a guide's setting is one the template reads.
export function readsAdjustment(reads: Set<string> | undefined, key: ThemeAdjustment["key"]) {
  if (!reads) return true;
  return reads.has(key === "spaceAbove" || key === "spaceBelow" ? `headings.${key}` : key);
}

export interface ThemeSelection {
  page: number;
  region: ThemeRegion;
}

export interface ThemeAdjustment {
  key:
    | "marginTop"
    | "marginBottom"
    | "marginLeft"
    | "marginRight"
    | "paragraphSpacing"
    | "titleSpaceBelow"
    | "spaceAbove"
    | "spaceBelow";
  value: number;
  level?: number;
  phase?: "start" | "move" | "end" | "cancel";
}

type Section =
  | "page"
  | "header"
  | "text"
  | "title"
  | "headings"
  | "lists"
  | "links"
  | "code"
  | "tables"
  | "captions";
const sections: Record<string, Section> = {
  text: "text",
  heading: "headings",
  title: "title",
  subtitle: "title",
  byline: "title",
  header: "header",
  footer: "header",
  list: "lists",
  quote: "links",
  link: "links",
  code: "code",
  table: "tables",
  caption: "captions",
  footnote: "captions",
  figure: "captions",
  equation: "text",
  toc: "headings",
};

export function sectionForRegion(region: ThemeRegion): Section {
  return sections[region.kind] ?? "page";
}

const labels: Record<string, string> = {
  text: "Body text",
  heading: "Heading",
  title: "Title",
  subtitle: "Subtitle",
  byline: "Byline",
  header: "Header",
  footer: "Footer",
  list: "List",
  quote: "Quote",
  link: "Link",
  code: "Code",
  table: "Table",
  caption: "Caption",
  footnote: "Footnote",
  figure: "Figure",
  equation: "Equation",
  toc: "Contents",
};

export function regionLabel(region: ThemeRegion): string {
  return region.kind === "heading"
    ? `Heading ${region.level}`
    : (labels[region.kind] ?? region.kind);
}

export function regionAt(
  regions: readonly ThemeRegion[],
  x: number,
  y: number,
): ThemeRegion | null {
  let hit: ThemeRegion | null = null;
  for (const region of regions) {
    if (region.w <= 0 || region.h <= 0) continue;
    if (x < region.x || y < region.y || x > region.x + region.w || y > region.y + region.h)
      continue;
    if (!hit || region.w * region.h < hit.w * hit.h) hit = region;
  }
  return hit;
}

export function adjustmentLimits(key: ThemeAdjustment["key"]) {
  if (key.startsWith("margin")) return { min: 0.25, max: 3, step: 0.05, unit: "in" };
  return {
    min: 0,
    max: key === "titleSpaceBelow" ? 144 : key === "paragraphSpacing" ? 48 : 96,
    step: 1,
    unit: "pt",
  };
}

export function clampAdjustment(key: ThemeAdjustment["key"], value: number): number {
  const { min, max, step } = adjustmentLimits(key);
  return Number(Math.min(max, Math.max(min, Math.round(value / step) * step)).toFixed(2));
}

// delta is signed toward increasing space; scale is CSS pixels per document point.
export function dragAdjustment(
  key: ThemeAdjustment["key"],
  initial: number,
  delta: number,
  scale: number,
): number {
  const units = key.startsWith("margin") ? 72 : 1;
  return clampAdjustment(key, initial + delta / (scale * units));
}

interface RegionPage {
  regions?: readonly ThemeRegion[] | null;
}
function sameStyleSource(a: ThemeRegion, b: ThemeRegion) {
  return a.kind === b.kind && a.line === b.line && a.level === b.level;
}

// Keep the occurrence, not its coordinates: reflow can move it to another page.
export function refreshSelection(
  selection: ThemeSelection,
  before: readonly RegionPage[],
  after: readonly RegionPage[],
): ThemeSelection | null {
  let occurrence = 0;
  let found = false;
  for (let page = 0; page < before.length && !found; page++) {
    for (const region of before[page].regions ?? []) {
      if (!sameStyleSource(region, selection.region)) continue;
      if (
        page === selection.page &&
        (region === selection.region ||
          (region.x === selection.region.x &&
            region.y === selection.region.y &&
            region.w === selection.region.w &&
            region.h === selection.region.h))
      ) {
        found = true;
        break;
      }
      occurrence++;
    }
  }
  if (!found) return null;
  for (let page = 0; page < after.length; page++) {
    for (const region of after[page].regions ?? []) {
      if (sameStyleSource(region, selection.region) && occurrence-- === 0) return { page, region };
    }
  }
  return null;
}
