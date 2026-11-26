// throws: TypeError: 6
// A failing run after a call's `?.` of a parenthesized chain (INT-073,
// I-346).
type H = { at?: (i: number) => unknown; push(x: number): number };
function main(): number {
  const arr: H = [5, 6];
  const x: { h: H } | undefined = { h: arr };
  throw new TypeError(String((x?.h.at)?.(1)));
}
