/** What a divider at `v` percent says to a screen reader. */
export function told(v: number) {
  const n = Math.round(v);
  return n === 0 ? "All after" : n === 100 ? "All before" : `${n}% before, ${100 - n}% after`;
}
