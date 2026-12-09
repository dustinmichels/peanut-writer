// cleanup.ts finds the pictures in the images folder nothing shows, to move
// them to the Trash.

import { DocService } from "@bindings/peanut-writer";
import { state, toast } from "@/lib/store";
import { run } from "./run";

export async function cleanUpPictures() {
  const names = await run("Unused pictures", () => DocService.UnusedImages(state.content));
  if (!names) return;
  if (!names.length) {
    toast("Every picture in the images folder is in use.", "success");
    return;
  }
  const thumbs = await Promise.all(names.map((n) => DocService.ImageURL(n)));
  state.dialog = {
    kind: "cleanup",
    title: "Unused pictures",
    lead: "Neither this document nor any other document or version in its folder shows these pictures. They'll go to the Trash, where you can put them back from.",
    confirm: "Move to Trash",
    items: names.map((n, i) => ({ id: n, label: n.replace(/^images\//, ""), thumb: thumbs[i] })),
    remove: (ids) =>
      run("Unused pictures", async () => {
        await DocService.TrashImages(ids);
        toast(
          `Moved ${ids.length} ${ids.length === 1 ? "picture" : "pictures"} to the Trash.`,
          "success",
        );
      }),
  };
}
