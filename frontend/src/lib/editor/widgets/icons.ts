// Icons drawn for the editor's widgets, and the × that deletes one.

import { type Item, kindName } from "@/lib/markdown";
import type { BlockToDelete } from "@/lib/editor/types";

// deleteButton is the red × shown on hover over a block widget.
export function deleteButton(title: string, onDelete: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = "pw-delete";
  b.title = title;
  b.textContent = "×";
  b.onmousedown = (e) => e.preventDefault();
  b.onclick = onDelete;
  return b;
}

// clearButton, beside a delete button, makes the block plain text again.
export function clearButton(title: string, onClear: () => void): HTMLButtonElement {
  const b = deleteButton(title, onClear);
  b.classList.add("pw-clear");
  b.textContent = "¶";
  return b;
}

// collapseButton, beside a delete button, folds the block below its first line
// or opens it again. Its ▾ turns while folded (editor-widgets.css).
export function collapseButton(onToggle: () => void): HTMLButtonElement {
  const b = deleteButton("Collapse or expand", onToggle);
  b.classList.add("pw-collapse");
  b.textContent = "▾";
  return b;
}

// itemBlock is a numbered item as a block to delete.
export function itemBlock(it: Item): BlockToDelete {
  return { name: `${kindName[it.kind]} ${it.number}`, from: it.from, to: it.to, label: it.label };
}

// gripIcon draws two columns of dots: something to take hold of.
export function gripIcon(): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("width", "14");
  svg.setAttribute("height", "14");
  for (const cx of [6, 10]) {
    for (const cy of [3.5, 8, 12.5]) {
      const c = document.createElementNS(ns, "circle");
      c.setAttribute("cx", String(cx));
      c.setAttribute("cy", String(cy));
      c.setAttribute("r", "1.4");
      c.setAttribute("fill", "currentColor");
      svg.append(c);
    }
  }
  return svg;
}
