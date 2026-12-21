// pictures.ts adds, replaces and removes figures.

import type { ChangeSpec } from "@codemirror/state";
import { DocService } from "@bindings/peanut-writer";
import { insertBlock, itemsField } from "@/lib/editor";
import {
  type FigureSpec,
  figureCaret,
  figureMarkdown,
  figureSpec,
  type Item,
  uniqueLabel,
} from "@/lib/markdown";
import { state } from "@/lib/store";
import { refLabel } from "./crossrefs";
import { run, view } from "./run";

function base64(file: Blob): Promise<string> {
  const { promise, resolve, reject } = Promise.withResolvers<string>();
  const r = new FileReader();
  r.onload = () => resolve(String(r.result).split(",", 2)[1] ?? "");
  r.onerror = () => reject(r.error);
  r.readAsDataURL(file);
  return promise;
}

function pastedName(file: File): string {
  if (file.name && file.name !== "image.png") return file.name;
  const ext = file.type.split("/")[1]?.replace("jpeg", "jpg").replace("svg+xml", "svg") || "png";
  return `pasted-image.${ext}`;
}

// addFigure inserts a figure for images already in the document's folder
// (a grid for two or more), then opens it for a caption.
export function addFigure(srcs: string[], at?: number) {
  const v = view();
  const grid = srcs.length > 1;
  const start = insertBlock(
    v,
    figureMarkdown({
      pictures: srcs.map((src) => ({ src, alt: "" })),
      caption: "",
      label: "",
      width: grid ? 0 : 70,
      position: "",
      columns: Math.min(srcs.length, 3),
      border: "",
    }),
    { at },
  );
  const item = v.state.field(itemsField).find((x) => x.kind === "figure" && x.from === start);
  if (item) state.dialog = { kind: "figure", item };
}

export async function insertImages(files: File[], pos: number) {
  for (const file of files) {
    const src = await run(`Adding ${file.name || "picture"}`, async () =>
      DocService.AddImage(pastedName(file), await base64(file)),
    );
    if (src) {
      addFigure([src], pos);
      pos = view().state.selection.main.head;
    }
  }
}

// insertImageFiles adds figures for image files on disk (dropped ones).
export async function insertImageFiles(paths: string[], pos: number) {
  for (const path of paths) {
    const src = await run(`Adding ${path.split(/[\\/]/).pop()}`, () =>
      DocService.AddImageFile(path),
    );
    if (src) {
      addFigure([src], pos);
      pos = view().state.selection.main.head;
    }
  }
}

export async function choosePicture() {
  const src = await run("Insert picture", () => DocService.ChooseImage());
  if (src) addFigure([src]);
}

// choosePictureGrid inserts a grid of the pictures chosen.
export async function choosePictureGrid() {
  const srcs = await run("Insert pictures", () => DocService.ChooseImages());
  if (srcs?.length) addFigure(srcs);
}

export async function replacePicture(): Promise<string> {
  return (await run("Replace picture", () => DocService.ChooseImage())) ?? "";
}

export async function addPictures(): Promise<string[]> {
  return (await run("Add pictures", () => DocService.ChooseImages())) ?? [];
}

// cropPicture stores blob, a crop of the picture at src, as a new file
// ("images/photo-cropped.jpg"), leaving the original for other figures; its
// src, or "" if it couldn't be stored.
export async function cropPicture(src: string, blob: Blob): Promise<string> {
  const stem = src
    .slice(src.lastIndexOf("/") + 1)
    .replace(/\.[^.]*$/, "")
    .replace(/-cropped(-\d+)?$/, "");
  const ext = blob.type.split("/")[1]?.replace("jpeg", "jpg") || "png";
  const name = `${stem}-cropped.${ext}`;
  return (
    (await run("Crop picture", async () => DocService.AddImage(name, await base64(blob)))) ?? ""
  );
}

// addPictureFiles copies image files on disk (dropped ones) into the document.
export async function addPictureFiles(paths: string[]): Promise<string[]> {
  const srcs: string[] = [];
  for (const path of paths) {
    const src = await run(`Adding ${path.split(/[\\/]/).pop()}`, () =>
      DocService.AddImageFile(path),
    );
    if (src) srcs.push(src);
  }
  return srcs;
}

// renamePictures renames picture files (new file names by src); the new srcs
// by old, or undefined if they couldn't be renamed.
export async function renamePictures(
  names: Map<string, string>,
): Promise<Map<string, string> | undefined> {
  if (!names.size) return new Map();
  const refs = await run("Rename picture", () =>
    DocService.RenameImages(Object.fromEntries(names)),
  );
  return refs ? new Map(Object.entries(refs) as [string, string][]) : undefined;
}

// applyFigure writes f in place of item's figure; with caret (an offset into
// f's caption), the cursor goes there, for a footnote or citation. Other
// figures showing a picture in renamed (new srcs by old) follow it.
export function applyFigure(
  item: Item,
  f: FigureSpec,
  caret?: number,
  renamed = new Map<string, string>(),
) {
  const v = view();
  const items = v.state.field(itemsField);
  const label = refLabel("fig", f.label) || uniqueLabel("fig", f.caption, items, item.label);
  const spec = { ...f, label };
  const changes: ChangeSpec[] = [{ from: item.from, to: item.to, insert: figureMarkdown(spec) }];
  for (const it of items) {
    if (it.kind !== "figure" || it.from === item.from) continue;
    if (!it.pictures?.some((p) => renamed.has(p.src))) continue;
    const pictures = it.pictures.map((p) => ({ ...p, src: renamed.get(p.src) ?? p.src }));
    changes.push({
      from: it.from,
      to: it.to,
      // Inside a list or quote, new lines carry its markers.
      insert: figureMarkdown({ ...figureSpec(it), pictures }).replaceAll(
        "\n",
        "\n" + (it.prefix ?? ""),
      ),
    });
  }
  const set = v.state.changes(changes);
  const start = set.mapPos(item.from, -1);
  v.dispatch({
    changes: set,
    selection: caret === undefined ? undefined : { anchor: start + figureCaret(spec, caret) },
    userEvent: "input",
  });
  v.focus();
}

export function deleteBlock(from: number, to: number) {
  const v = view();
  const doc = v.state.doc;
  // Take the blank lines after it too.
  let end = to;
  while (end < doc.length && doc.sliceString(end, end + 1) === "\n") end++;
  v.dispatch({ changes: { from, to: end }, userEvent: "delete" });
  v.focus();
}
