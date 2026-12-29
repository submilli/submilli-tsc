// result: 0
// An element read by an index off the value of `Object.assign` with an
// array: the array's, or the one of the target or of an earlier source that
// the array has none for (PRF-145, I-1736). Each has an element that takes
// a number (row `object-assign-index-source`, O-581).
function listed(xs: number[] | undefined, i: number): string {
  const r = Object.assign({ 0: true, 9: 1, z: 1 }, xs);
  const a: number | boolean | undefined = r[i];
  return typeof a;
}
function paired(t: [number, number] | undefined, i: number): string {
  const r = Object.assign({ 5: true, 9: 1 }, t);
  const a: number | boolean | undefined = r[i];
  return typeof a;
}
function optional(xs: number[], o: { 0?: string; 9?: number }, i: number): string {
  const r = Object.assign(o, xs);
  const a: number | string | undefined = r[i];
  return typeof a;
}
function earlier(xs: number[], i: number): string {
  const a: number | string | undefined = Object.assign({}, { 1: "s", 9: 1 }, xs)[i];
  return typeof a;
}
function summed(xs: number[]): number {
  const r = Object.assign({ 0: 1 }, xs);
  let s = 0;
  for (let i = 0; i < 2; i++) {
    s += r[i] ?? 0;
  }
  return s;
}
function main(): number {
  if (listed([5], 0) !== "number" || listed(undefined, 0) !== "boolean") return 1;
  if (listed(undefined, 1) !== "undefined" || listed([], 0) !== "boolean") return 2;
  if (paired([5, 6], 0) !== "number" || paired(undefined, 5) !== "boolean") return 3;
  if (paired(undefined, 1) !== "undefined") return 4;
  if (optional([], { 0: "a" }, 0) !== "string" || optional([], {}, 0) !== "undefined") return 5;
  if (earlier([], 1) !== "string" || earlier([1, 2], 1) !== "number") return 6;
  return summed([5]) + summed([]) - 6;
}
