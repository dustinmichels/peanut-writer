// Searching ordered things: scroll sync's anchors.

// bisect is the first i in [lo, hi) where ok(i) holds (hi if none), for ok
// false up to some i and true from there.
export function bisect(lo: number, hi: number, ok: (i: number) => boolean): number {
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (ok(mid)) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}

// inOrder keeps the most items of xs (in order) that are also in order by
// before: the longest such run. Blocks a float or a second column puts out of
// source order go; the rest are anchors.
export function inOrder<T>(xs: T[], before: (a: T, b: T) => boolean): T[] {
  const tails: number[] = []; // tails[k]: the index ending the lowest run of k+1 so far
  const prev: number[] = [];
  xs.forEach((x, i) => {
    const k = bisect(0, tails.length, (j) => !before(xs[tails[j]], x));
    prev[i] = k > 0 ? tails[k - 1] : -1;
    tails[k] = i;
  });
  const out: T[] = [];
  for (let i = tails.length ? tails[tails.length - 1] : -1; i >= 0; i = prev[i]) out.push(xs[i]);
  return out.reverse();
}
