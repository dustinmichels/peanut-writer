// Words and excerpts: counting words, and text as it reads, for lists and
// the sentence around a mention.

import { type Block, footnoteLabel, paragraphs, readBlocks } from "./blocks";
import { blockStart } from "./footnotes";
import { readFrontMatter } from "./frontMatter";
import { figureOf } from "./items";

// Word's count: each Chinese or Japanese character is a word, and a
// hyphenated word (`self-driving`) is one.
const cjk = /[\p{sc=Han}\p{sc=Hiragana}\p{sc=Katakana}ー]/gu;

// Lines that are directives, not words (as internal/doc reads them): page
// breaks, the table of contents and where the references go.
export const directiveLines =
  /^[ \t]*(?:\\pagebreak|\\newpage|\[TOC\](?:\{[^}\n]*\})?|\[[Rr]eferences\])[ \t]*$/gm;

const noteMark = new RegExp(String.raw`(?<!\\)\[\^${footnoteLabel}\]`, "g");

// Use block boundaries so a detached "Figure:" paragraph stays in the prose
// and indented continuations disappear with their footnote.
export function statsBody(text: string): string {
  let from = readFrontMatter(text).to;
  if (!text.includes("![", from) && !text.includes("[^", from)) return text.slice(from);

  let body = "";
  function visit(blocks: Block[]) {
    for (const b of paragraphs(blocks)) {
      if (b.type === "quote" || b.type === "item") visit(b.children);
      else {
        const skip =
          b.type === "note"
            ? b.note
            : b.type === "paragraph" && b.lines[0].text.startsWith("![") && figureOf(b);
        if (!skip) continue;
        body += text.slice(from, skip.from) + "\n";
        from = skip.to;
      }
    }
  }
  visit(readBlocks(text, from).children);
  return (body + text.slice(from)).replace(noteMark, " ");
}

// quotes false leaves out block quotes' words (their `>` lines).
export function wordCount(text: string, quotes = true): number {
  let body = statsBody(text).replace(/```[\s\S]*?```/g, " ");
  if (!quotes) body = body.replace(/^ {0,3}>.*$/gm, " ");
  body = body
    .replace(directiveLines, " ")
    .replace(/!\[[^\]]*\]\([^)]*\)(\{[^}]*\})?/g, " ")
    .replace(/\{#[^}]*\}/g, " ")
    .replace(/[#>*_`~|:]+/g, " ");
  let n = 0;
  const rest = body.replace(cjk, () => (n++, " "));
  return (
    n + (rest.match(/[\p{L}\p{N}][\p{L}\p{N}'’]*(?:-[\p{L}\p{N}][\p{L}\p{N}'’]*)*/gu)?.length ?? 0)
  );
}

// sectionWords splits text at its ATX headings (not those in code fences)
// and counts each section's words, its heading's included, so they add up
// to wordCount(text, quotes). Words before the first heading are a section
// titled "". from–to is where the section is in text.
export function sectionWords(
  text: string,
  quotes = true,
): { level: number; title: string; words: number; from: number; to: number }[] {
  const start = readFrontMatter(text).to;
  const cuts: { at: number; level: number; title: string }[] = [{ at: start, level: 0, title: "" }];
  let fence = "";
  for (let at = start; at < text.length;) {
    const nl = text.indexOf("\n", at);
    const end = nl < 0 ? text.length : nl;
    const line = text.slice(at, end);
    const f = /^ {0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    if (f && (!fence || (f[0] === fence[0] && f.length >= fence.length))) fence = fence ? "" : f;
    else if (!fence) {
      const h = /^ {0,3}(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/.exec(line);
      if (h)
        cuts.push({ at, level: h[1].length, title: plain(h[2].replace(/\{#[^}]*\}/g, "")).trim() });
    }
    at = end + 1;
  }
  return cuts
    .map((c, i) => {
      const to = cuts[i + 1]?.at ?? text.length;
      return {
        level: c.level,
        title: c.title,
        words: wordCount(text.slice(c.at, to), quotes),
        from: c.at,
        to,
      };
    })
    .filter((s, i) => i > 0 || s.words > 0);
}

// plain strips Markdown inline marks and footnote marks, for showing captions
// in lists.
export function plain(s: string): string {
  return s
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/(?<!\\)\[\^[^\]\s]+\]/g, "")
    .replace(/[*_`~]/g, "")
    .replace(/==(\S(?:[^=]*\S)?)==/g, "$1")
    .replace(/\\(.)/g, "$1");
}

// --- Excerpts ----------------------------------------------------------------

// Where a sentence ends: its stop, any closing quotes or brackets and
// footnote marks, before what doesn't carry on in lower case (“e.g. this”
// goes on).
const sentenceStop = /[.!?](?:["'”’)\]]|\[\^[^\]\s]+\])*(?=\s+[^\s\p{Ll}]|\s*$)/gu;
// What starts a block's text: heading, quote and list markers, a note's label.
const blockLead = /^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+|\[\^[^\]\s]+\]:\s*)*/;
// Lines a paragraph doesn't run back into, nor on from.
const ownLine = /^\s{0,3}(?:#|\||```|~~~|\$\$)/;
const excerptMax = 200;

// sentenceAround is the sentence holding from–to in text, as written on one
// line: its text before from and after to, and where it starts and ends in
// text. It stays within the paragraph, or the table cell, and is cut short
// (with “…”) when it runs long.
export function sentenceAround(
  text: string,
  from: number,
  to: number,
): { before: string; after: string; start: number; end: number } {
  const lineStart = (pos: number) => text.lastIndexOf("\n", pos - 1) + 1;
  const lineEnd = (pos: number) => {
    const i = text.indexOf("\n", pos);
    return i < 0 ? text.length : i;
  };
  let a = lineStart(from);
  let b = lineEnd(to);
  if (/^\s*\|/.test(text.slice(a, b))) {
    a = text.lastIndexOf("|", from - 1) + 1;
    const i = text.indexOf("|", to);
    if (i >= 0 && i < b) b = i;
  } else {
    const own = ownLine.test(text.slice(a, b));
    while (!own && a > 0 && !blockStart.test(text.slice(a, lineEnd(a)))) {
      const prev = lineStart(a - 1);
      const line = text.slice(prev, a - 1);
      if (line.trim() === "" || ownLine.test(line)) break;
      a = prev;
    }
    while (!own && b < text.length) {
      const next = text.slice(b + 1, lineEnd(b + 1));
      if (next.trim() === "" || blockStart.test(next)) break;
      b = lineEnd(b + 1);
    }
    a += blockLead.exec(text.slice(a, from))![0].length;
  }
  // The stops around the mention; one it's part of (a footnote mark after a
  // stop) ends the sentence with it.
  let start = a;
  let end = b;
  for (const m of text.slice(a, b).matchAll(sentenceStop)) {
    const stop = a + m.index! + m[0].length;
    if (stop <= from) start = stop;
    else {
      end = Math.max(stop, to);
      break;
    }
  }
  // Without the spaces after a stop that begins it.
  while (start < from && /\s/.test(text[start])) start++;
  let before = text.slice(start, from).replace(/\s+/g, " ");
  let after = text.slice(to, end).replace(/\s+/g, " ").trimEnd();
  if (before.length > excerptMax)
    before = "…" + before.slice(before.indexOf(" ", before.length - excerptMax) + 1);
  if (after.length > excerptMax) after = after.slice(0, after.lastIndexOf(" ", excerptMax)) + "…";
  return { before, after, start, end };
}

// readable is Markdown as it reads: cross-references as refText has them,
// without footnote marks or inline marks.
export function readable(s: string, refText: (label: string) => string): string {
  return plain(
    s.replace(/@((?:fig|tbl|eq):[A-Za-z0-9_-]*[A-Za-z0-9_])/g, (_, l: string) => refText(l)),
  );
}
