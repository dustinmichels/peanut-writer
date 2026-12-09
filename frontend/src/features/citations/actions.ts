// What the citation manager's ribbon, dialog and pane do: cite at the
// cursor, open the dialog, show the References pane, sync the document's
// sources with Zotero and keep them up to date, and open the website or file
// a reference links to.

import { Browser } from "@wailsio/runtime";
import { Service } from "@bindings/peanut-writer/internal/citations";
import type { Audit } from "@bindings/peanut-writer/internal/citations/models";
import type { Reference } from "@bindings/peanut-writer/internal/refs/models";
import { setMeta } from "@/lib/actions";
import { type Citation, citationMarkdown } from "@/lib/markdown";
import { editor, errorText, state, toast } from "@/lib/store";
import { type Intent, referencesChanged, refs, syncsZotero, zoteroSync } from "./store";
import { describe } from "./text";

// website is the web page a reference links to, if its URL is one.
export const website = (r: Reference) => (/^https?:\/\//i.test(r.url) ? r.url : "");

export const openWebsite = (url: string) => Browser.OpenURL(url);

// openSourceFile opens the file the reference of key links to, at the page
// a citation's locator starts at ("p. 4", "pp. 4–7", "p. ix"), if it has one.
export async function openSourceFile(key: string, locator = "") {
  const page = /^(?:pp?\.?|pages?)?\s*(\d+|[ivxlcdm]+)\b/i.exec(locator.trim())?.[1] ?? "";
  try {
    await Service.OpenFile(key, page);
  } catch (e) {
    toast(`Open file: ${errorText(e)}`, "error");
  }
}

function view() {
  const v = editor.value;
  if (!v) throw new Error("the editor isn't ready");
  return v;
}

// insertCitation cites the sources of keys, each with its locator ("p. 4"),
// at the cursor, or in place of the citation `at`.
export function insertCitation(keys: string[], locators: string[], at?: Citation) {
  const v = view();
  const { from, to } = at ?? v.state.selection.main;
  const before = at ? "" : v.state.sliceDoc(from - 1, from);
  const text = (before && !/[\s(]/.test(before) ? " " : "") + citationMarkdown(keys, locators);
  v.dispatch({
    changes: { from, to, insert: text },
    selection: { anchor: from + text.length },
    userEvent: "input",
  });
  v.focus();
}

// removeCitation deletes the citation `at`, with the space before it when
// it ends a sentence or clause ("as shown [@a]." reads "as shown.").
export function removeCitation(at: Citation) {
  const v = view();
  const doc = v.state.doc;
  const spaced =
    doc.sliceString(at.from - 1, at.from) === " " &&
    !/[^\s.,;:!?)]/.test(doc.sliceString(at.to, at.to + 1));
  const from = spaced ? at.from - 1 : at.from;
  v.dispatch({
    changes: { from, to: at.to },
    selection: { anchor: from },
    userEvent: "delete",
  });
  v.focus();
}

// openCitations opens the citation dialog, at its list or (intent) a
// reference's form, the import, or a citation to change.
export function openCitations(intent: Intent | null = null) {
  refs.intent = intent;
  state.dialog = { kind: "citation" };
}

export function toggleReferencesPane() {
  refs.paneOpen = !refs.paneOpen;
  localStorage.setItem("referencesPane", refs.paneOpen ? "1" : "0");
}

// syncZotero sets which Zotero collection the document's sources sync with:
// one's path ("My Library / Thesis"), "all" for the whole library, or "" to
// stop. It's the front matter's `zotero`, an edit undo can take back.
export function syncZotero(to: string) {
  const was = syncsZotero.value;
  setMeta({ zotero: to });
  if (!to) toast("Stopped syncing with Zotero. The document keeps its references.", "success");
  else if (!was) toast("Syncing with Zotero: Citation adds sources from it.", "success");
}

// auditSources is the cited sources outside the Zotero collection the
// document syncs with (a path, or "all"), or null if there are none or it
// couldn't tell (said in a toast).
export async function auditSources(collection: string): Promise<Audit | null> {
  try {
    const a = await Service.AuditSources(state.content, collection);
    return a.elsewhere?.length || a.handEntered?.length || a.missing?.length ? a : null;
  } catch (e) {
    toast(`Zotero: ${errorText(e)}`, "error");
    return null;
  }
}

// updateSources fetches every cited source from Zotero afresh (the others
// stay as they are), then warns of cited sources outside the collection.
export async function updateSources() {
  let res;
  try {
    res = await Service.UpdateSources(state.content);
  } catch (e) {
    toast(`Update sources: ${errorText(e)}`, "error");
    return;
  }
  referencesChanged();
  toast(
    `Updated ${res.sources} ${res.sources === 1 ? "source" : "sources"} from Zotero.`,
    "success",
  );
  const audit = await auditSources(zoteroSync.value);
  if (audit) openCitations({ audit });
}

// cleanUpSources lists the references the document doesn't cite, to delete
// them from its .bib file.
export async function cleanUpSources() {
  let list;
  try {
    list = await Service.UnusedReferences(state.content);
  } catch (e) {
    toast(`Unused sources: ${errorText(e)}`, "error");
    return;
  }
  if (!list.length) {
    toast("The document cites every source in its references.", "success");
    return;
  }
  state.dialog = {
    kind: "cleanup",
    title: "Unused sources",
    lead: `The document doesn't cite these sources. Deleting them takes them out of its references (its .bib file)${syncsZotero.value ? "; Zotero keeps its copies" : ""}.`,
    confirm: "Delete",
    items: list.map((r) => ({ id: r.key, label: `@${r.key}`, detail: describe(r) })),
    remove: async (keys) => {
      try {
        await Service.DeleteReferences(keys);
      } catch (e) {
        toast(`Unused sources: ${errorText(e)}`, "error");
        return;
      }
      await referencesChanged();
      toast(`Deleted ${keys.length} ${keys.length === 1 ? "source" : "sources"}.`, "success");
    },
  };
}
