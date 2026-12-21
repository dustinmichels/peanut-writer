// The Markdown editor: CodeMirror with Word-like conveniences. Unless the
// Markdown is shown, its marks are out of sight: headings, emphasis, links,
// quotes and bullets read as formatted text, figures, tables and display
// equations as pictures, grids and drawn math, cross-references as "Figure
// 2", and the front matter as a document properties card. Math in a line
// stays as its TeX, set apart.

export {
  activeMarks,
  type BlockStyle,
  blockStyleAt,
  clearFormatting,
  indentListLess,
  indentListMore,
  insertBlock,
  insertDivider,
  inlineMath,
  insertFootnote,
  insertText,
  type LinkAt,
  linkAt,
  noteText,
  selectLine,
  type Mark,
  setBlockStyle,
  setCallout,
  toggleCodeBlock,
  toggleList,
  toggleMark,
  writeNote,
} from "./commands";
export { type SlashItem, slashCompletions } from "./completion";
export { crossRefs, equationsField, itemsField, textOf } from "./fields";
export { focusedLines, focusSection } from "./focus";
export { cursorBlock, cursorHeading } from "./hidden";
export { goTo, goToFlash, lineScrollTop, revealLine, revealMargin, revealSource } from "./reveal";
export { createEditor, replaceDoc } from "./setup";
export { setLineNumbers, setShowMarkdown } from "./theme";
export type { BlockToDelete, Handlers } from "./types";
export { pictureURL } from "./widgets/figure";
