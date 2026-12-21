# Templates

A template is the whole look of a document: page size and margins, fonts, colors, and how headings, captions, tables and
the title block are set. Switching templates never changes your text ([why](./style-and-content)).

## Choosing a template

The **Design** tab shows six templates on a sample page (always the one in use); click one and the preview changes.
Point at one of your own templates there and its × deletes it. **See More** (or **Design → Change Template…**) lists
every template beside your document. Pick a tag on the left to narrow the list or **All** to clear the filter. Type in
the search box to find templates by name, description or tag; ↑ and ↓ pick one and **Enter** keeps it. Click a
template to preview it: **Done** keeps it, **Cancel** goes back. **Customize** and **Create New** keep it and open it in
Customize or Template Studio. The choice is saved in the document. The
[command palette](./writing#the-command-palette) has a command per template too (_Template: Academic_…).

![The Design tab: each template on a sample page, then Customize and Manage Templates](/screenshots/design-tab.png)

## Built-in templates

| Template            | Looks like                                                                                      |
| ------------------- | ----------------------------------------------------------------------------------------------- |
| **Classic**         | Timeless and calm: Georgia, pine-green headings, italic subheads, 1-inch margins. Default.      |
| **Field Guide**     | A naturalist’s reference with forest-green ink, orange accents and field notes.                 |
| **Broadsheet**      | A newspaper with a full-width masthead, a ruled issue line, two columns and pull quotes.        |
| **Academic**        | A LaTeX article: Computer Modern, numbered sections, justified text, centered title.            |
| **Concert Program** | A chamber music program with centered type, plum and gold ornament and room for movements.      |
| **Studio Résumé**   | A creative CV with a cobalt nameplate, contact details on the right and ruled section labels.   |
| **Pelagic**         | A coastal essay with layered waves, a setting sun and centered italic pull quotes.              |
| **Perigee**         | A research brief with an orbital diagram, numbered sections and monospaced captions.            |
| **Wayfinder**       | An itinerary with a transit map and station markers beside each main heading.                   |
| **Bicycle**         | A road bike on the title's road, spoked-wheel bullets, a bike riding the footer.                |
| **Common Ground**   | A housing report or tenant newsletter: a street of homes, a house beside each main heading.     |
| **Wordy**           | A fresh Word document: Aptos, blue headings, 1-inch margins.                                    |
| **Basic**           | Plain and compact: Times New Roman 11 pt, single spaced, bold body-size headings, all black.    |
| **Minimal**         | Quiet Swiss-style sans: black and grays, generous white space, hairline rules.                  |
| **Memo**            | An office memo: From / Date / Re / Subject between navy rules, a summary bar, "Page n of N".    |
| **Report**          | A business report: serif body, crisp sans headings, a teal accent, running headers.             |
| **Technical**       | Docs and specs: PT Sans, numbered headings in slate blue, code panels, quotes as note callouts. |
| **Journal**         | A two-column paper: STIX Two at 10 pt, numbered sections, title and abstract across the top.    |
| **Manuscript**      | An APA-style paper ready to submit: Times 12 pt, double spaced, indented paragraphs.            |
| **Book**            | Long writing: Palatino, a title page, each chapter on a new page, indented justified text.      |
| **Elegant**         | A finely set book page: old-style serif, justified text, small-caps headings, claret.           |
| **Editorial**       | A modern magazine feature: Iowan Old Style text, Avenir Next headlines, brick red, pull quotes. |
| **Peanut**          | Warm and friendly: rounded headings, roasted-peanut browns, soft cream table headers.           |
| **Peanut Lite**     | Peanut without the peanut icons.                                                                |

For **Studio Résumé**, put your name in Title, your role in Subtitle and your profile in Abstract. Header, Author,
Topic and Date stack on the right, so you can use them for your location, email and portfolio. In **Broadsheet**,
Title names the paper, Topic, Date and Author form the issue line, and each top-level heading starts a story.
For **Concert Program**, use a top-level heading for each composer, a second-level heading for the piece and
[manual line breaks](../reference/syntax) between movements. A block quote sets off the intermission.

In **Bicycle**, the footer's little bike rides further along on each page, reaching the end on the last.

## Customizing one document

**Design → Customize** gives the open document its own copy of the template selected in the gallery (picking another
template there and customizing again starts afresh from that one). The editor becomes a panel of choices:

- **Template**: the one it's based on. Changing it keeps your changes.
- **Fonts**: body, heading and code fonts, and the body size. Each font is shown in itself; type to find one. _No
  preview_ marks a font Typst has but the app can't draw (such as those built into Typst).
- **Layout**: line spacing (single, 1.5 or double), the bullet for every list level, an icon before each heading
  (a peanut, §, ❧, ◆, ▸, ★ or ✦; in Peanut it replaces the peanut on top-level headings), heading numbers (none,
  1.1, I.1, I.A.1 or A.1), and the footer (the template's, the page number alone, or none; Peanut's has a peanut).
- **Colors**: text, headings, title, captions, accent and table headers.

The preview follows each change, and every change applies to the whole document. **Done** goes back to the editor;
**Remove Customization** goes back to the original template; **More in Template Studio…** carries on there with these
changes. **Save as Template** (in the panel, or on **Design**) adds it to your templates for any document to use. A
customized document's own template shows first in the gallery; its × removes the customization.

![Customizing a document's template: fonts and colors on the left, the preview following on the right](/screenshots/customize.png)

The customization is saved beside the document as `Name.template.json` and reaches both the PDF and the Word file.

## Designing a template in Template Studio

**Design → Template Studio** lets you set every part of the look, not just a few choices. It starts from the template the
document uses (with any Customize changes). The editor, outline and toolbar step aside, leaving the document on the left
and its styles on the right; **Done** brings them back.

Work on the page itself, like a browser's inspector:

- **Click anything** (the title, a heading, a paragraph, a list, a quote, a link, code, a table, a caption, a
  footnote, the header or the page number) to see the settings that style it. A change applies to every element
  of that kind, not only the one you clicked.
- **Drag the dashed margin guides** to move a margin. With a heading, the title block or a paragraph selected, drag
  the guide above or below it to change its spacing. Escape cancels a drag.
- **From the keyboard**: Tab to the page, the arrow keys step through its elements, Tab again reaches the guides,
  and the arrow keys nudge them.
- **Undo** and **Redo** step through changes; a whole drag is one step.
- **Margin guides** hides or shows the guides; **Clear selection** goes back to the whole document's settings.
- **Sample text** swaps the page for placeholder text with one of everything (headings, lists, a quote, a table,
  code, an equation, a footnote), for styling what your document doesn't have yet; **Your document** swaps back.

The settings, by section:

- **Page**: paper, each margin, one to three columns and the gap between them.
- **Header & footer**: the header's alignment, size, color, italics and a rule under it; page numbers (none, `1`,
  `Page 1`, `1 of 9` or `– 1 –`), left, centered or right.
- **Text**: body, heading and code fonts, size, text and accent colors, line and paragraph spacing, first-line
  indent, justification and hyphenation.
- **Title block**: the title's size, color, weight, case and alignment, the subtitle and byline, a rule, and the space
  before the text.
- **Headings**: each level's size, weight, italics, color, case, alignment, space above and below, and a rule above or
  below; numbering, an icon, and a new page for each chapter.
- **Lists, links, quotes, code, tables, captions and footnotes**: bullets per level and their color; link color and
  underline; quotes as a bar, an indent or a box; code background and size; tables ruled, gridded, lined or minimal,
  with header colors and striped rows; caption size, color, label style and placement.

![Template Studio: the document with its margin guides on the left, each heading level's settings on the right](/screenshots/template-studio.png)

The illustrated templates (Field Guide, Broadsheet, Concert Program, Studio Résumé, Pelagic, Perigee, Wayfinder,
Bicycle and Common Ground) draw their own artwork (Field Guide's treeline and ruler, Concert Program's frame), so
Template Studio keeps drawing them their own way and shows only the settings they read; the rest of the panel's sections
step aside.

**Start from…** replaces the look with any template's. **Reset to Template** drops the changes. **Save as Template**
adds it to your templates; a document using one of them can open it in Template Studio and **Update** it. The
document's template is saved beside it as `Name.template.json`. Word gets what Word's styles can hold: one margin (the
average of left and right), the first heading level's color and weight for every level, and the first bullet.

## Managing your own templates

**Design → Manage Templates** lists the templates you've made or been sent. For each you can **Use** it, **Edit** its
name and description (where **Edit Files…** shows its files in Finder), **Share** it as a `.zip`, or **Delete** it
(documents using it go back to _Classic_). **Import…** adds a shared `.zip`; **Open Folder** shows the templates
folder. Both are also in the Design menu.

To write one from scratch, see [Making your own template](../reference/custom-templates).
