# Figures, tables and references

You never type a number. Caption a picture, table or equation, refer to it, and Peanut Writer counts.

## Pictures

Drag a picture onto the editor, paste one, or use **Insert → Picture** (drop pictures on its dialog or choose them;
two or more make a grid). It's copied into the document's `images/` folder and shown in the editor.

- **Hover** a picture to place it left, centered or right.
- **Drag its corner** to resize it. Its size is a percentage of the text width, so it fits every template.
- **Drag its grip (⠿)** to move it.
- **Click it** to open its dialog: caption, file name (renaming the file updates every figure that shows it),
  reference name, size, position, **Wrap text around it** (the paragraphs after it flow beside it, then on below) and a
  border (line, rounded or shadow, plus any the template adds).
- **Crop…** in that dialog keeps only the area you drag out. It's saved as a new file (`photo-cropped.jpg`), so the
  original stays as it was. SVG and WebP pictures can't be cropped.

A picture with a caption becomes a numbered figure: "Figure 1: Sales over time".

**Insert → Picture Grid** sets several pictures side by side as one figure, with one caption and one number. A grid's
dialog adds, removes, reorders and replaces pictures and sets the layout: pick one of the **Layout** buttons (with up
to four pictures, every way of splitting them into rows), or type the pictures per row: `3` for rows of three, or
`2, 1` for two side by side, then one full width. **Add more…** on an ordinary figure turns it into a grid.

## Tables

**Insert → Table**, pick a size, and fill in the grid. Click a table to reopen the grid to add and remove rows and
columns, align columns and set the caption and reference name. Drag the grip (⠿) at the left of its bar to move it.
Tables are numbered separately from figures. **Insert → Paste Table** turns cells copied from Excel or Google Sheets, or
CSV text, into a table.

## Footnotes and citations in captions

**Footnote…** and **Citation…** beside the caption in a figure's or table's dialog add one at the caption's cursor, as
in the text. In the editor, click a caption's footnote number or citation to change it.

## Equations

**Insert → Equation** opens the equation dialog: write the math in LaTeX (with buttons for fractions, roots, sums, Greek
letters and symbols), see it drawn as you type, and give it a reference name to number it "(1)". With text selected in
a line, it makes that text math in the sentence instead. In the editor an equation is a block drawn as it will print:
a double click reopens the dialog, and its grip (⠿) moves it. To type it instead, see [Math](../reference/syntax#math).

## Cross-references

**Figures & Tables → Cross-reference**, or typing `@`, lists every figure, table and numbered equation with its
current number; pick one to insert a reference. It reads "Figure 2" and updates when things are added, removed or
moved. Renaming a reference name, in its dialog or in the Markdown, updates the references to it, unless the new name
is already taken.

Click a reference to point it somewhere else, or **Unlink** it to keep "Figure 2" as plain text. A reference to
something that no longer exists shows as **??** in the preview and is listed in the status bar's notes; clicking it
offers **Remove**.

**Figures & Tables** previews every figure and table in order; click one to open its dialog. A figure's dialog lists
each sentence that refers to it; click a sentence to go there.

## In Word

Captions are real Word captions and references are real cross-reference fields, so numbers still update when someone
edits the Word file. Math, inline or not, is a picture of the typeset formula: it looks right but can't be edited in
Word's equation editor.
