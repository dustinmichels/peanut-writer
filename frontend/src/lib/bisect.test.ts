import { expect, test } from "bun:test";
import { inOrder } from "./bisect";

// Blocks by source line, each at a place down the pages: a figure floated to
// the next page (line 5), and a second column starting back at the top (8).
test("inOrder keeps the longest run of blocks going down the pages", () => {
  const down = new Map([
    [1, 10],
    [2, 20],
    [5, 90],
    [6, 30],
    [7, 40],
    [8, 15],
    [9, 50],
  ]);
  const kept = inOrder([...down.keys()], (a, b) => down.get(a)! < down.get(b)!);
  expect(kept).toEqual([1, 2, 6, 7, 9]);
  expect(inOrder([], () => true)).toEqual([]);
});
