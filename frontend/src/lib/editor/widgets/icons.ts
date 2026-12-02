// Icons drawn for the editor's widgets, and the × that deletes one.

import type { Item } from "@/lib/markdown";
import type { Handlers } from "@/lib/editor/types";

// deleteButton is the red × shown on hover over a figure or table; item is
// the block as the document has it at the click.
export function deleteButton(
  title: string,
  item: () => Item | undefined,
  handlers: Handlers,
): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = "pw-delete";
  b.title = title;
  b.textContent = "×";
  b.onmousedown = (e) => e.preventDefault();
  b.onclick = () => {
    const it = item();
    if (it) handlers.deleteItem(it);
  };
  return b;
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
