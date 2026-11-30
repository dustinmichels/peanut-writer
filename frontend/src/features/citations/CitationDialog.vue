<script setup lang="ts">
// CitationDialog cites sources at the cursor, from the document's references
// (Name.bib), which it adds to, edits (ReferenceForm) and imports into
// (ImportPanel); or, in a document that syncs with Zotero, from the Zotero
// collection its front matter names, through Better BibTeX, copied into
// those references when cited. It asks which collection to sync with on
// turning syncing on, and until Zotero is open with Better BibTeX, shows how
// to set them up.
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
  useTemplateRef,
  watch,
} from "vue";
import {
  BookOpen,
  Braces,
  Check,
  FileUp,
  Pencil,
  Plus,
  Trash2,
} from "lucide-vue-next";
import { Service } from "@bindings/peanut-writer/internal/citations";
import type { Audit } from "@bindings/peanut-writer/internal/citations/models";
import type { Reference } from "@bindings/peanut-writer/internal/refs/models";
import type {
  Collection,
  Source,
} from "@bindings/peanut-writer/internal/zotero/models";
import Modal from "@/components/ui/Modal.vue";
import ImportPanel from "./ImportPanel.vue";
import ReferenceForm from "./ReferenceForm.vue";
import ZoteroSetup from "./ZoteroSetup.vue";
import SourceLinks from "./SourceLinks.vue";
import {
  auditSources,
  insertCitation,
  removeCitation,
  syncZotero,
} from "./actions";
import {
  byKey,
  checkZotero,
  referencesChanged,
  refs,
  syncsAll,
  syncsZotero,
  zotero,
  zoteroReady,
  zoteroSync,
} from "./store";
import { authorsShort, blank, plain, whoWhen } from "./text";
import { errorText, state, toast } from "@/lib/store";
import type { Citation } from "@/lib/markdown";

const emit = defineEmits<{ close: [] }>();

// A source listed: from the document's references, or from Zotero.
interface Row {
  key: string;
  who: string;
  year: string;
  title: string;
  container: string;
  ref?: Reference;
  zotero?: Source;
}

// Opened to how to set up Zotero (Set Up on the ribbon), or to which
// collection to sync with (turning Sync Zotero on), and the one chosen.
const settingUp = ref(false);
const choosing = ref(false);
const choice = ref("all");
// The cited sources outside the collection synced with, while they show.
const audit = ref<Audit | null>(null);
const query = ref("");
const results = ref<Source[]>([]);
const picked = ref<Row[]>([]);
const cursor = ref(0);
const locator = ref("");
const error = ref("");
const searching = ref(false);
const busy = ref(false);
const search = useTemplateRef("search");
const listEl = useTemplateRef("listEl");

// The reference being added (old "") or edited, while the form shows; the
// import, while it shows; or the BibTeX file, while it shows (null otherwise).
const editing = ref<{ reference: Reference; old: string } | null>(null);
const importing = ref(false);
const bib = ref<string | null>(null);
async function showBib() {
  try {
    bib.value = await Service.BibTeX();
  } catch (e) {
    error.value = errorText(e);
  }
}
// The BibTeX split into colored parts: entry types, keys, field names and
// comments; the rest (values, braces) plain.
const bibParts = computed(() => {
  const text = bib.value ?? "";
  const parts: { text: string; cls?: string }[] = [];
  let at = 0;
  const push = (s: string | undefined, cls?: string) =>
    s && parts.push({ text: s, cls });
  for (const m of text.matchAll(
    /(@\w+)(\s*\{\s*)([^,\s]*)|^(\s*)([\w:.-]+)(\s*=)|(%.*)$/gm,
  )) {
    push(text.slice(at, m.index));
    push(m[1], "type");
    push(m[2]);
    push(m[3], "key");
    push(m[4]);
    push(m[5], "field");
    push(m[6]);
    push(m[7], "comment");
    at = m.index + m[0].length;
  }
  push(text.slice(at));
  return parts;
});
// The citation in the text being changed, when opened from one.
const changing = ref<Citation | null>(null);
// What it cites, as the document's references have it (missing if not).
const cited = computed(
  () =>
    changing.value?.keys.map((key) => ({ key, ref: byKey.value.get(key) })) ??
    [],
);
const form = useTemplateRef("form");
const importer = useTemplateRef("importer");

const docRows = computed<Row[]>(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean);
  return refs.list
    .map((r) => ({
      key: r.key,
      who: authorsShort(r.authors),
      year: r.year,
      title: plain(r.title),
      container: plain(r.container),
      ref: r,
    }))
    .filter((row) => {
      const text = [
        row.key,
        ...(row.ref.authors ?? []),
        row.year,
        row.title,
        row.container,
      ]
        .join(" ")
        .toLowerCase();
      return words.every((w) => text.includes(w));
    });
});
const zoteroRows = computed<Row[]>(() =>
  results.value.map((s) => ({
    key: s.key,
    who: s.authors,
    year: s.year,
    title: s.title,
    container: s.container,
    zotero: s,
  })),
);
const rows = computed(() =>
  syncsZotero.value ? zoteroRows.value : docRows.value,
);

// The setup shows in place of the rest until Zotero is ready.
const setup = computed(
  () =>
    settingUp.value ||
    ((syncsZotero.value || choosing.value) && !zoteroReady.value),
);
async function check() {
  await checkZotero();
  if (
    !zoteroReady.value ||
    settingUp.value ||
    !(syncsZotero.value || choosing.value)
  )
    return;
  error.value = "";
  await loadCollections();
  if (choosing.value) return;
  await nextTick();
  search.value?.focus();
  find();
}

// Once Set Up finds Zotero ready, on to which collection to sync with.
function startZotero() {
  settingUp.value = false;
  choosing.value = true;
  check();
}

// Turning syncing on warns of cited sources outside the collection.
async function confirmSync() {
  syncZotero(choice.value);
  choosing.value = false;
  audit.value = await auditSources(choice.value);
  if (!audit.value) nextTick(() => search.value?.focus());
}

const auditCollection = computed(() =>
  syncsAll.value
    ? "your Zotero library"
    : (syncCollection.value?.name ?? zoteroSync.value),
);
const auditLabel = (k: string) => {
  const r = byKey.value.get(k);
  return r ? `${whoWhen(r)}. ${plain(r.title) || "Untitled"}` : "";
};
// importToZotero adds the hand-entered sources to Zotero, in the collection.
async function importToZotero() {
  const keys = audit.value?.handEntered ?? [];
  busy.value = true;
  try {
    const res = await Service.ImportToZotero(keys, zoteroSync.value);
    referencesChanged();
    toast(
      res.rekeyed?.length
        ? `Imported ${keys.length} into Zotero, but it gave ${res.rekeyed.map((k) => "@" + k).join(", ")} other keys: those stay as entered here.`
        : `Imported ${res.imported} into Zotero.`,
      res.rekeyed?.length ? "info" : "success",
    );
    emit("close");
  } catch (e) {
    error.value = errorText(e);
  } finally {
    busy.value = false;
  }
}

// Zotero's collections, to sync with one; the one front matter names stays
// listed even if Zotero has no such collection.
const collections = ref<Collection[]>([]);
const collectionsLoaded = ref(false);
async function loadCollections() {
  try {
    collections.value = (await Service.ZoteroCollections()) ?? [];
    collectionsLoaded.value = true;
  } catch (e) {
    error.value = errorText(e);
  }
}
const manyLibraries = computed(
  () => new Set(collections.value.map((c) => c.library)).size > 1,
);
const collectionLabel = (c: Collection) =>
  manyLibraries.value ? `${c.library} › ${c.name}` : c.name;
// The collection the document syncs with; null for the whole library, or
// while it isn't found.
const syncCollection = computed(() =>
  syncsAll.value
    ? null
    : (collections.value.find((c) => c.path === zoteroSync.value) ?? null),
);
const missing = computed(
  () =>
    syncsZotero.value &&
    !syncsAll.value &&
    collectionsLoaded.value &&
    !syncCollection.value,
);

const isPicked = (r: Row) => picked.value.some((p) => p.key === r.key);
const toggle = (r: Row) => {
  picked.value = isPicked(r)
    ? picked.value.filter((p) => p.key !== r.key)
    : [...picked.value, r];
};
// The locator ("p. 4") goes after the last source picked.
const locatorFor = computed(() => picked.value.at(-1)?.key ?? "");

// Zotero searches run once typing pauses; only the latest one's answer is
// shown. With a collection chosen, an empty search lists all of it. The
// document's references are filtered as you type.
let timer: ReturnType<typeof setTimeout> | undefined;
let asked = 0;
function find() {
  clearTimeout(timer);
  if (!syncsZotero.value || setup.value || choosing.value) return;
  const q = query.value.trim();
  const inside = syncCollection.value;
  const n = ++asked;
  if ((!q && !inside) || (!syncsAll.value && !inside)) {
    results.value = [];
    searching.value = false;
    return;
  }
  searching.value = true;
  timer = setTimeout(
    async () => {
      try {
        const found = (await Service.SearchSources(q, inside)) ?? [];
        if (n !== asked) return;
        results.value = found;
        cursor.value = 0;
        error.value = "";
      } catch (e) {
        if (n === asked) {
          error.value = errorText(e);
          // Zotero may have been closed meanwhile: then the setup shows. Only
          // the status is asked: retrying would clear the error, or loop.
          checkZotero();
        }
      } finally {
        if (n === asked) searching.value = false;
      }
    },
    q ? 250 : 0,
  );
}
watch(query, () => {
  cursor.value = 0;
  find();
});
watch(() => [zoteroSync.value, syncCollection.value], find);

function back() {
  editing.value = null;
  importing.value = false;
  bib.value = null;
  nextTick(() => search.value?.focus());
}

async function saved(r: Reference) {
  const fresh = !editing.value?.old;
  await referencesChanged();
  back();
  const row = docRows.value.find((x) => x.key === r.key);
  if (fresh && row && !isPicked(row)) toggle(row);
}

async function deleted(key: string) {
  picked.value = picked.value.filter((p) => p.key !== key);
  await referencesChanged();
  back();
}

function imported(n: number) {
  toast(`Imported ${n} ${n === 1 ? "reference" : "references"}.`, "success");
  back();
}

async function submit() {
  if (editing.value) {
    form.value?.save();
    return;
  }
  if (importing.value) {
    importer.value?.submit();
    return;
  }
  if (bib.value !== null) {
    back();
    return;
  }
  if (setup.value) {
    if (zoteroReady.value) startZotero();
    else check();
    return;
  }
  if (choosing.value) {
    confirmSync();
    return;
  }
  if (audit.value) {
    if (audit.value.handEntered?.length) importToZotero();
    else emit("close");
    return;
  }
  if (!picked.value.length) {
    const r = rows.value[cursor.value];
    if (!r) return;
    picked.value = [r];
  }
  const fromZotero = picked.value.flatMap((p) => (p.zotero ? [p.zotero] : []));
  busy.value = true;
  try {
    if (fromZotero.length) {
      await Service.AddSources(fromZotero);
      referencesChanged();
    }
    // A key kept keeps its locator; the field's is the last one's.
    const was = new Map(
      changing.value?.keys.map((k, i) => [k, changing.value!.locators[i]]),
    );
    const keys = picked.value.map((p) => p.key);
    insertCitation(
      keys,
      keys.map((k, i) =>
        i === keys.length - 1 ? locator.value : (was.get(k) ?? ""),
      ),
      changing.value ?? undefined,
    );
    emit("close");
  } catch (e) {
    error.value = errorText(e);
    if (fromZotero.length) checkZotero();
  } finally {
    busy.value = false;
  }
}

function remove() {
  removeCitation(changing.value!);
  emit("close");
}

function key(e: KeyboardEvent) {
  if (
    e.metaKey ||
    e.ctrlKey ||
    state.cheatSheet ||
    editing.value ||
    importing.value ||
    bib.value !== null ||
    setup.value ||
    choosing.value ||
    audit.value
  )
    return;
  if (e.key === "ArrowDown")
    cursor.value = Math.min(cursor.value + 1, rows.value.length - 1);
  else if (e.key === "ArrowUp") cursor.value = Math.max(cursor.value - 1, 0);
  else if (
    e.key === "Enter" &&
    e.target === search.value &&
    rows.value[cursor.value]
  ) {
    // Enter picks the highlighted source; ⌘↩ inserts.
    toggle(rows.value[cursor.value]);
  } else return;
  e.preventDefault();
  nextTick(() =>
    listEl.value?.children[cursor.value]?.scrollIntoView({ block: "nearest" }),
  );
}

const title = computed(() => {
  if (editing.value)
    return editing.value.old ? "Edit reference" : "New reference";
  if (importing.value) return "Import references";
  if (bib.value !== null) return "BibTeX";
  if (setup.value && zotero.status) return "Set up Zotero";
  if (choosing.value) return "Sync with Zotero";
  if (audit.value) return "Sources outside Zotero";
  return changing.value ? "Change citation" : "Citation";
});

onMounted(() => {
  window.addEventListener("keydown", key);
  // Opened to a reference's form or the import (from the References pane or
  // a citation's hint), or to how to set up Zotero.
  const intent = refs.intent;
  refs.intent = null;
  if (intent && "edit" in intent) {
    const r = byKey.value.get(intent.edit);
    if (r) editing.value = { reference: r, old: r.key };
  } else if (intent && "add" in intent)
    editing.value = {
      reference: { ...blank(), key: intent.key ?? "" },
      old: "",
    };
  else if (intent && "import" in intent) importing.value = true;
  else if (intent && "bibtex" in intent) showBib();
  else if (intent && "setup" in intent) {
    settingUp.value = true;
    checkZotero();
  } else if (intent && "sync" in intent) {
    choosing.value = true;
    check();
  } else if (intent && "audit" in intent) {
    audit.value = intent.audit;
    loadCollections();
  } else {
    if (intent && "cite" in intent) {
      // The sources it cites start picked, those not in the references too.
      const c = intent.cite;
      changing.value = c;
      picked.value = c.keys.map(
        (k) =>
          docRows.value.find((r) => r.key === k) ?? {
            key: k,
            who: "",
            year: "",
            title: "",
            container: "",
          },
      );
      locator.value = c.locators.at(-1) ?? "";
    }
    if (syncsZotero.value) check();
    nextTick(() => search.value?.focus());
  }
});
onUnmounted(() => {
  window.removeEventListener("keydown", key);
  clearTimeout(timer);
  asked++; // a search still running is answered to no one
});
</script>

<template>
  <Modal :title="title" wide @close="emit('close')" @submit="submit">
    <ReferenceForm
      v-if="editing"
      ref="form"
      :reference="editing.reference"
      :old="editing.old"
      @saved="saved"
      @deleted="deleted"
    />
    <ImportPanel v-else-if="importing" ref="importer" @imported="imported" />
    <template v-else-if="bib !== null">
      <pre
        v-if="bib"
        class="bib"
        tabindex="0"
        aria-label="The document's BibTeX"
      ><span v-for="(p, i) in bibParts" :key="i" :class="p.cls">{{ p.text }}</span></pre>
      <p v-else class="hint">No references yet.</p>
      <p class="hint">
        The document's references as kept in <code>Name.bib</code> beside it
        (BibLaTeX).
        {{
          syncsZotero
            ? "Cite a source to add it; Update fetches them from Zotero again."
            : "Change them with New reference, Import, or a reference's edit button."
        }}
      </p>
    </template>
    <template v-else-if="audit">
      <p class="lead">
        Some sources this document cites aren't in {{ auditCollection }}.
      </p>
      <section v-if="audit.handEntered?.length" class="audit">
        <h4>Entered by hand: Zotero doesn't have them</h4>
        <ul>
          <li v-for="k in audit.handEntered" :key="k">
            <code>@{{ k }}</code> {{ auditLabel(k) }}
          </li>
        </ul>
        <p class="hint">
          Import adds them to Zotero as new items, in
          {{
            syncsAll
              ? "the collection selected in Zotero's window"
              : auditCollection
          }}, and makes these references copies of them.
        </p>
      </section>
      <section v-if="audit.elsewhere?.length" class="audit">
        <h4>In Zotero, but not in {{ auditCollection }}</h4>
        <ul>
          <li v-for="k in audit.elsewhere" :key="k">
            <code>@{{ k }}</code> {{ auditLabel(k) }}
          </li>
        </ul>
        <p class="hint">
          They still cite fine. To keep the collection complete, add them to it
          in Zotero.
        </p>
      </section>
      <section v-if="audit.missing?.length" class="audit">
        <h4>Not in the document's references</h4>
        <ul>
          <li v-for="k in audit.missing" :key="k">
            <code>@{{ k }}</code>
          </li>
        </ul>
        <p class="hint">
          Their citations show as missing: cite them from Zotero again, or
          remove them.
        </p>
      </section>
      <p v-if="error" class="none error">
        <img src="/peanut.svg" alt="" /> {{ error }}
      </p>
    </template>
    <template v-else>
      <div v-if="setup && !zotero.status" class="none">
        <img src="/peanut.svg" alt="" /> Looking for Zotero…
      </div>
      <ZoteroSetup
        v-else-if="setup"
        :status="zotero.status"
        :checking="zotero.checking"
        @check="check"
      />
      <template v-else-if="choosing">
        <label class="field">
          Sync this document's sources with
          <select v-model="choice">
            <option value="all">All of Zotero</option>
            <option v-for="c in collections" :key="c.path" :value="c.path">
              {{ collectionLabel(c) }}
            </option>
          </select>
        </label>
        <p v-if="error" class="none error">
          <img src="/peanut.svg" alt="" /> {{ error }}
        </p>
        <p class="hint">
          Citation then searches it, and copies each source you cite into the
          document's references (<code>Name.bib</code>); Update fetches them
          from Zotero again. The choice is kept in the front matter, as
          <code>zotero:</code>.
        </p>
      </template>
      <template v-else>
        <div v-if="cited.length" class="cited">
          <span class="label">Cites</span>
          <div v-for="c in cited" :key="c.key" class="cited-row">
            <template v-if="c.ref">
              <span class="src"
                ><span class="who">{{ whoWhen(c.ref) }}</span>
                <span class="title">{{
                  plain(c.ref.title) || "Untitled"
                }}</span></span
              >
              <SourceLinks :r="c.ref" />
            </template>
            <span v-else class="src missing"
              >@{{ c.key }} isn't in this document's references</span
            >
          </div>
        </div>
        <div class="search">
          <label class="field">
            {{
              !syncsZotero
                ? "Search the document's references"
                : syncCollection
                  ? `Search ${syncCollection.name}`
                  : "Search Zotero"
            }}
            <input
              ref="search"
              v-model="query"
              placeholder="An author, a title or a year"
              autocomplete="off"
              spellcheck="false"
            />
          </label>
          <label v-if="syncsZotero" class="field collection">
            Synced with
            <select
              :value="syncsAll ? 'all' : zoteroSync"
              @change="syncZotero(($event.target as HTMLSelectElement).value)"
            >
              <option value="all">All of Zotero</option>
              <option v-if="missing" :value="zoteroSync">
                {{ zoteroSync }} (not found)
              </option>
              <option v-for="c in collections" :key="c.path" :value="c.path">
                {{ collectionLabel(c) }}
              </option>
            </select>
          </label>
          <template v-else>
            <button
              type="button"
              class="btn"
              @click="editing = { reference: blank(), old: '' }"
            >
              <Plus :size="16" /> New reference
            </button>
            <button
              type="button"
              class="btn"
              title="Add BibTeX or RIS"
              @click="importing = true"
            >
              <FileUp :size="16" /> Import…
            </button>
          </template>
          <button
            type="button"
            class="btn"
            title="See the references as BibTeX"
            @click="showBib"
          >
            <Braces :size="16" /> BibTeX
          </button>
        </div>
        <div v-if="missing" class="none error">
          <img src="/peanut.svg" alt="" />
          Zotero has no collection “{{ zoteroSync }}”: choose another to sync
          with.
        </div>
        <div
          v-else-if="error || (!syncsZotero && refs.error)"
          class="none error"
        >
          <img src="/peanut.svg" alt="" />
          {{ error || refs.error }}
        </div>
        <div v-else-if="rows.length" ref="listEl" class="list">
          <div
            v-for="(r, i) in rows"
            :key="(r.zotero?.library ?? '') + ':' + r.key"
            class="row"
            :class="{ on: i === cursor, picked: isPicked(r) }"
            @mousemove="cursor = i"
            @click="toggle(r)"
          >
            <Check v-if="isPicked(r)" :size="16" class="tick" />
            <BookOpen v-else :size="16" />
            <span class="src">
              <span class="who"
                >{{ r.who || "No author"
                }}<template v-if="r.year"> · {{ r.year }}</template></span
              >
              <span class="title">{{ r.title || "Untitled" }}</span>
              <span v-if="r.container" class="in">{{ r.container }}</span>
            </span>
            <code>@{{ r.key }}</code>
            <SourceLinks v-if="r.ref" :r="r.ref" />
            <button
              v-if="r.ref"
              type="button"
              class="btn icon"
              title="Edit reference"
              @click.stop="editing = { reference: r.ref, old: r.key }"
            >
              <Pencil :size="14" />
            </button>
          </div>
        </div>
        <div v-else class="none">
          <img src="/peanut.svg" alt="" />
          {{
            syncsZotero
              ? searching
                ? "Searching…"
                : query.trim()
                  ? syncCollection
                    ? "Nothing in this collection matches."
                    : "Nothing in your Zotero library matches."
                  : syncCollection
                    ? "This collection has no sources with a citation key."
                    : "Type to search your Zotero library."
              : !refs.loaded
                ? "Reading the references…"
                : refs.list.length
                  ? "None of the document's references match."
                  : "No references yet: add one with New reference, or Import some."
          }}
        </div>
        <label class="field">
          Page or section
          <span v-if="locatorFor" class="for">for @{{ locatorFor }}</span>
          <input
            v-model="locator"
            placeholder="e.g. p. 4"
            :disabled="!picked.length"
          />
        </label>
        <p class="hint">
          Enter picks a source; pick several to cite them together. Citations
          read
          <code>[@key]</code> in the text, and the reference list goes at the
          end, or where a line holds <code>[References]</code>. The citation
          style (APA, Chicago…) is under Style on the ribbon.
          <template v-if="!syncsZotero">
            To add sources from Zotero instead, turn on Sync Zotero on the
            ribbon.
          </template>
        </p>
      </template>
    </template>
    <template #footer>
      <template v-if="editing || importing || bib !== null">
        <span style="flex: 1" />
        <button type="button" class="btn" @click="back">Back</button>
        <button
          v-if="editing"
          type="submit"
          class="btn primary"
          :disabled="form?.busy"
        >
          Save
        </button>
        <button
          v-else-if="importing"
          type="submit"
          class="btn primary"
          :disabled="importer?.busy"
        >
          {{ importer?.count ? `Import ${importer.count}` : "Read" }}
        </button>
      </template>
      <template v-else-if="audit">
        <span style="flex: 1" />
        <button type="button" class="btn" @click="emit('close')">
          Keep as they are
        </button>
        <button
          v-if="audit.handEntered?.length"
          type="submit"
          class="btn primary"
          :disabled="busy"
        >
          {{
            busy
              ? "Importing…"
              : `Import ${audit.handEntered.length} into Zotero`
          }}
        </button>
      </template>
      <template v-else>
        <button v-if="changing" type="button" class="btn" @click="remove">
          <Trash2 :size="14" /> Remove
        </button>
        <span v-if="picked.length" class="count"
          >{{ picked.length }} picked</span
        >
        <span style="flex: 1" />
        <button type="button" class="btn" @click="emit('close')">Cancel</button>
        <button v-if="setup && zoteroReady" type="submit" class="btn primary">
          Continue
        </button>
        <button
          v-else-if="choosing && !setup"
          type="submit"
          class="btn primary"
        >
          Sync
        </button>
        <button
          v-else-if="!setup"
          type="submit"
          class="btn primary"
          :disabled="busy || (!picked.length && !rows[cursor])"
        >
          {{ changing ? "Change" : "Insert" }}
        </button>
      </template>
    </template>
  </Modal>
</template>

<style scoped>
.search .field.collection {
  flex: none;
  width: 220px;
}
.search {
  display: flex;
  align-items: flex-end;
  gap: 10px;
}
.search .field {
  flex: 1;
}
pre.bib {
  margin: 0;
  height: 360px;
  min-height: 80px;
  resize: vertical;
  overflow: auto;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--math);
  font-family: var(--mono);
  font-size: 12px;
  white-space: pre-wrap;
}
pre.bib .type {
  color: var(--accent-ink);
  font-weight: 600;
}
pre.bib .key {
  color: var(--roast);
}
pre.bib .field {
  color: var(--muted);
}
pre.bib .comment {
  color: var(--marks);
  font-style: italic;
}
.search .btn {
  display: flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
}
.list {
  display: flex;
  flex-direction: column;
  max-height: 300px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 4px;
}
.row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border-radius: 8px;
  cursor: default;
}
.row > svg {
  color: var(--accent-ink);
  flex: none;
}
.row.on {
  background: var(--cream);
}
.row.picked {
  box-shadow: inset 0 0 0 1.5px var(--accent);
}
.src {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}
.src > span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.who {
  color: var(--roast);
  font-weight: 600;
}
.in {
  color: var(--muted);
  font-size: 12px;
  font-style: italic;
}
code {
  flex: none;
  font-family: var(--mono);
  font-size: 11px;
  color: var(--muted);
}
.lead {
  margin: 0;
}
.audit {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 12px;
  border-radius: 12px;
  background: var(--panel);
}
.audit h4 {
  margin: 0;
  font-size: 13px;
  color: var(--roast);
}
.audit ul {
  margin: 0;
  padding-left: 18px;
  max-height: 140px;
  overflow: auto;
}
.cited {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 8px 10px;
  border-radius: 12px;
  background: var(--panel);
}
.cited .label {
  color: var(--muted);
  font-size: 12px;
}
.cited-row {
  display: flex;
  align-items: center;
  gap: 10px;
}
.cited-row .src {
  flex-direction: row;
  gap: 6px;
}
.missing {
  color: var(--muted);
  font-style: italic;
}
.none {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 18px;
  border-radius: 12px;
  background: var(--panel);
  color: var(--quote);
}
.none.error {
  color: var(--danger);
}
.none img {
  width: 22px;
}
.for {
  color: var(--muted);
  font-weight: normal;
}
.count {
  color: var(--muted);
  font-size: 12px;
}
.hint {
  margin: 0;
  font-size: 12px;
  color: var(--muted);
}
</style>
