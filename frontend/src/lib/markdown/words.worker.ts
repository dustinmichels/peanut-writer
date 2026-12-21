// words.worker.ts counts a document's words off the main thread (see
// countWords in lib/actions/documents.ts).

import { wordCount } from "./text";

const scope = self as unknown as Worker;
scope.onmessage = (e: MessageEvent<string>) => scope.postMessage(wordCount(e.data));
