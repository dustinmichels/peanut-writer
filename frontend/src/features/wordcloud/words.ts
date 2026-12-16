// Which words and phrases a word cloud shows: how often each word that isn't
// a stop word occurs in Markdown, with two-word phrases that recur.

import { directiveLines, readFrontMatter } from "@/lib/markdown";
import { stopWords } from "./stopWords";

export interface WordFrequency {
  text: string;
  value: number;
}

// prose is the text of Markdown as it reads, without code, math, pictures,
// links' targets, citations, footnote marks, labels and HTML; line breaks
// and punctuation stay, as where phrases end.
function prose(markdown: string): string {
  return markdown
    .slice(readFrontMatter(markdown).to)
    .replace(/^ {0,3}(`{3,}|~{3,})[\s\S]*?^ {0,3}\1/gm, "\n")
    .replace(directiveLines, "\n")
    .replace(/\$\$[\s\S]*?\$\$|\$[^$\n]+\$/g, "\n")
    .replace(/`[^`\n]*`/g, " ")
    .replace(/!\[[^\]]*\]\([^)]*\)(\{[^}]*\})?/g, "\n")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[[^\]]*@[^\]]*\]|\[\^[^\]\s]+\]|\{[#.][^}]*\}|<[^>]+>/g, " ")
    .replace(/\b(?:https?:\/\/|www\.)\S+|@[\p{L}\p{N}_:.-]+/giu, " ")
    .replace(/’/g, "'");
}

// wordFrequencies counts the words of markdown that aren't stop words (and
// are 2 letters or more) and, with phrases, the pairs of them side by side
// within a sentence that occur twice or more; most frequent first.
export function wordFrequencies(markdown: string, phrases: boolean): WordFrequency[] {
  const singles = new Map<string, number>();
  const pairs = new Map<string, number>();
  const keep = (w: string) => w.length > 1 && !stopWords.has(w);
  for (const run of prose(markdown).split(/[.?!;:,()[\]"“”\n]+/)) {
    // Lowercase, possessive 's dropped ("Ada's" counts as "ada"); hyphenated words stay whole.
    const ws = (run.match(/\p{L}+(?:[-']\p{L}+)*/gu) ?? []).map((w) =>
      w.toLowerCase().replace(/'s$/, ""),
    );
    ws.forEach((w, i) => {
      if (!keep(w)) return;
      singles.set(w, (singles.get(w) ?? 0) + 1);
      const pair = `${w} ${ws[i + 1]}`;
      if (phrases && i + 1 < ws.length && keep(ws[i + 1]))
        pairs.set(pair, (pairs.get(pair) ?? 0) + 1);
    });
  }
  return [...singles, ...[...pairs].filter(([, n]) => n > 1)]
    .map(([text, value]) => ({ text, value }))
    .sort((a, b) => b.value - a.value || a.text.localeCompare(b.text));
}
