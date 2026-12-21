// Reading and writing the parts of Peanut Writer's Markdown the editor
// helps with: front matter, figures, tables, equations, captions and labels.
// The Go side (internal/doc) is what renders; this mirrors its rules closely
// enough to number things the same way while typing.

export type { Position } from "./attrs";
export { type Citation, citationMarkdown, citations } from "./cites";
export { displayMathClose } from "./fences";
export {
  type FootnoteMark,
  type Footnotes,
  type FootnoteScan,
  gatherFootnotes,
  renumberFootnotes,
  rescanFootnotes,
  scanFootnotes,
} from "./footnotes";
export { type Meta, readFrontMatter, writeFrontMatter } from "./frontMatter";
export {
  borderClass,
  captionMarkdown,
  type DisplayEquation,
  equationMarkdown,
  type FigureSpec,
  figureBorders,
  figureCaret,
  figureMarkdown,
  figureSpec,
  type Item,
  type ItemScan,
  type Kind,
  kindName,
  type Picture,
  type RefAt,
  linkText,
  relabelChanges,
  rescanItems,
  scan,
  scanItems,
  uniqueLabel,
} from "./items";
export {
  type Align,
  emptyTable,
  parseDelimited,
  parseTable,
  type Table,
  writeTable,
} from "./tables";
export {
  directiveLines,
  plain,
  readable,
  sentenceAround,
  sectionWords,
  statsBody,
  wordCount,
} from "./text";
