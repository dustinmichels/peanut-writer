# Keeping documents' looks stable when templates change

A document names its template by ID (its folder name, e.g. `minimal`) in front matter. `Name.template.json` exists
only once customized, and holds `Base` plus a style delta; only Template Studio themes store the whole look. An unknown ID
silently becomes Default (`Get` in `internal/templates/templates.go`).

## Idea considered: always store a copy of the theme with the document

Rejected for built-ins:

- Fixes and improvements to a built-in would never reach existing documents.
- A real copy means storing `template.typ` too, which `Custom` can't hold: new format and load path.
- Stored `.typ` copies must keep compiling against future Typst and `style.typ` changes.
- Clutters plain `.md` files with a `Name.template.json` even when nothing was customized.
- Doesn't protect plain customizations anyway: they reference `Base` by ID.

## Plan instead

- **Built-in IDs are permanent.** Display names (`"name"` in `template.json`) can change freely.
- **Fixes and small refinements**: edit in place; every document gets them.
- **Redesigns** that would change existing documents' look: ship as a new ID (e.g. `classic-2`); keep the old one
  working, optionally hidden from the picker.
- **Retiring or renaming an ID**: add an alias map checked first in `Get`:

  ```go
  // Built-in IDs that were renamed or retired, so old documents still resolve.
  var renamed = map[string]string{"old-id": "new-id"}
  ```

## Maybe: copy user-installed templates into the document

Non-built-in templates aren't on the recipient's machine, so a shared `.peanut` falls back to Default. Copying those
(only) into the document would fix sharing. Possibly with an "Update from installed template" action.

Cheaper alternative: when the base is missing, warn clearly ("Uses template 'Foo', not installed — showing Default")
instead of switching silently. `Problem` already explains missing templates.

## Unchecked

- Whether front matter or `.template.json` ever stores a display name instead of the ID.
- How `.peanut` packages are bundled when shared.
