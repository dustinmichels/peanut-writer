// App state shared by the components: the open document, the preview, and
// what the cursor is on (for the ribbon).

import { computed, markRaw, reactive, shallowRef, watch } from "vue";
import type { EditorView } from "@codemirror/view";
import { DocService } from "@bindings/peanut-writer";
import type { RecentFile } from "@bindings/peanut-writer/models";
import type { Template } from "@bindings/peanut-writer/internal/templates/models";
import type { Heading } from "@bindings/peanut-writer/internal/doc/models";
import type { Version } from "@bindings/peanut-writer/internal/versions/models";
import type { Backup } from "@bindings/peanut-writer/internal/backup/models";
import type { Page } from "@bindings/peanut-writer/internal/render/models";
import type { BlockStyle, BlockToDelete, LinkAt, Mark } from "@/lib/editor";
import type { DisplayEquation, Item, RefAt, Table } from "@/lib/markdown";
import type { Toast } from "./toasts";

export type Dialog =
  | { kind: "figure"; item: Item }
  | { kind: "table"; item?: Item; cols?: number; rows?: number; table?: Table }
  | { kind: "deleteBlock"; block: BlockToDelete } // a widget's ×, to confirm deleting
  // An equation to edit, or (none) a new one, maybe of the lines in replace.
  | { kind: "equation"; eq?: DisplayEquation; tex?: string; replace?: { from: number; to: number } }
  | { kind: "pasteTable" }
  | { kind: "picture" } // pictures for a new figure
  | { kind: "crossref"; at?: RefAt }
  | { kind: "citation" }
  | { kind: "referenceSettings" }
  | { kind: "link"; at: LinkAt }
  // A new footnote, or (label) the note of a mark that has none.
  | { kind: "footnote"; label?: string }
  | { kind: "footnotes" } // every footnote, beside its mark's sentence
  | { kind: "properties" }
  | { kind: "settings"; query?: string } // query pre-fills the filter box
  | { kind: "about" }
  | { kind: "shortcuts" }
  | { kind: "stats" } // words per section, now and in each backup
  | { kind: "recent"; files: RecentFile[] }
  | { kind: "browseRecent"; files: RecentFile[] }
  | { kind: "start"; files: RecentFile[] }
  | { kind: "templates" }
  | { kind: "designs" } // every template, with the document in the one picked
  | { kind: "saveTemplate" }
  | { kind: "commands"; query?: string } // query pre-fills the search box
  | ({ kind: "cleanup" } & Cleanup);

// Cleanup lists files or references nothing uses, to pick which go.
export type Cleanup = {
  title: string;
  lead: string;
  confirm: string; // the button that removes the picked ones
  items: { id: string; label: string; detail?: string; thumb?: string }[];
  remove: (ids: string[]) => Promise<unknown>;
};

export const state = reactive({
  path: "",
  name: "Untitled",
  saved: "", // the content as last saved (or opened)
  content: "",
  dirty: false,
  synced: null as string | null, // the content the PDF and Word copies were last synced from
  opened: null as string | null, // the content as opened; null once saved to another file
  autosaved: false, // an autosave just ran (shown briefly in the title bar)

  pages: [] as Page[], // the latest render's, each with its SVG
  renderError: "",
  warnings: [] as string[],
  rendering: false,
  typstError: "",
  version: "", // the app's, recorded in the front matter on saving
  updates: false, // whether this build can check for updates (builds of a release)
  outline: [] as Heading[], // the headings, from the latest render
  outlineOpen: localStorage.getItem("outline") !== "0", // the outline beside the preview; open unless hidden
  outlineDepth: Number(localStorage.getItem("outlineDepth")) || 6, // heading levels the outline shows, from its top one; 6 for all
  currentHeading: 0, // source line of the outline heading the editor is scrolled to; 0 for none
  focusSection: localStorage.getItem("focusSection") === "1", // the editor shows one section alone (the outline's toggle)
  focusedHeading: 0, // source line of the heading of the section the editor shows alone; 0 for none
  pickedHeading: null as number | null, // source line of the heading picked in the outline while it has focus
  scrollLinked: true, // the editor and preview scroll together; only the link button unlinks them
  versionsOpen: localStorage.getItem("versions") === "1", // the named versions beside the editor
  versions: [] as Version[], // the document's named versions, newest first
  backups: [] as Backup[], // its automatic backups, newest first
  previewOpen: localStorage.getItem("preview") !== "0", // the preview beside the editor; always shown while customizing
  split: Number(localStorage.getItem("split")) || 0.5, // the editor's share of the width it splits with the preview

  templates: [] as Template[],
  template: "classic", // the template the preview used
  custom: null as Template | null, // the document's own template (Design → Customize), if it has one
  customizing: false, // the editor pane shows the document's own template's fonts and colors
  sampleDoc: false, // Template Studio's preview shows sample text in place of the document
  items: markRaw([] as Item[]),
  words: 0,
  selectedWords: null as number | null, // words in the selection; null when nothing's selected

  marks: new Set<Mark>(),
  block: "p" as BlockStyle | "code" | "list",

  zoom: 0, // preview zoom as a fraction; 0 = fit the page to the pane
  // The editor shows the document's Markdown rather than hiding its marks.
  showMarkdown: localStorage.getItem("showMarkdown") === "1",
  lineNumbers: localStorage.getItem("lineNumbers") === "1", // the editor's line-number gutter
  showPeanut: true, // Peanut beside the ribbon tabs (Settings)
  peanutBusy: false, // Peanut's activity level is "busy", not "chill" (Settings)
  peanutPad: false, // the Peanut controller floats over the window
  autoFormat: true, // saving formats the Markdown with oxfmt (Settings)
  headingCase: "none", // auto format's heading case: none, title or sentence (Settings)
  topLevelH2: false, // ## is the top-level heading (Settings)
  formatting: false, // auto format is running
  formatError: "", // why auto format last failed, if it did
  syncOnSave: false, // saving also syncs the PDF and Word copies (Settings)
  syncOnQuit: false, // quitting or opening another document also syncs them (Settings)
  fitZoom: 1,
  dialog: null as Dialog | null,
  cheatSheet: false, // the Markdown cheat sheet, shown over any dialog
  toasts: [] as Toast[],
});

// Saving does something with unsaved changes, or for a document without a file.
export const canSave = computed(() => state.dirty || !state.path);
// Syncing does something unless the copies came from this very text.
export const canSync = computed(() => state.synced !== state.content);
// The copies are behind edits made since the document was opened or last
// synced, once it has a file. With Sync on quit, closing the window waits
// for the editor to sync them.
export const behindCopies = computed(
  () => !!state.path && state.content !== (state.synced ?? state.opened),
);
watch(
  () => state.syncOnQuit && behindCopies.value,
  (behind) => DocService.SetUnsynced(behind),
);
// The templates the document can use: its own first, if it has one.
export const docTemplates = computed(() =>
  state.custom ? [state.custom, ...state.templates] : state.templates,
);

export const editor = shallowRef<EditorView | null>(null);
