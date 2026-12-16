// Handlers are how the editor reaches the app: dialogs to open, pictures to
// find, and word of each change.

import { EditorState } from "@codemirror/state";
import type { DisplayEquation, Item, RefAt } from "@/lib/markdown";
import type { LinkAt } from "./commands";

export interface Handlers {
  editFigure(item: Item): void;
  editTable(item: Item): void;
  // A figure's or table's × was clicked: ask before deleting it.
  deleteItem(item: Item): void;
  editEquation(eq: DisplayEquation): void;
  editProperties(): void;
  editRef(at: RefAt): void;
  // ⌘K, or a link was clicked: add a link, or change the one there.
  editLink(at: LinkAt): void;
  // A footnote mark was clicked: open its note to edit (or write, if none).
  editNote(label: string): void;
  // ⌥⌘F: write a new footnote at the cursor.
  newNote(): void;
  // Dropped files arrive through Wails (see EditorPane), not DOM drop events.
  pasteImages(files: File[], pos: number): void;
  imageURL(src: string): Promise<string>;
  // A display equation drawn, as a data URL; "" when it can't be.
  equationURL(tex: string): Promise<string>;
  changed(state: EditorState, docChanged: boolean): void;
}
