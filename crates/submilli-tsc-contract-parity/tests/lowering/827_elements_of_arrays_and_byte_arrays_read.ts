// result: 0
// The reads of the elements of unions whose objects read them two ways,
// told apart by `instanceof Uint8Array` and `Array.isArray` (INT-120,
// I-168), arrays held at a record type too (I-299).
function r0(x: number[] | Uint8Array): number { return x[0]; }
function ri(x: number[] | Uint8Array, i: number): number { return x[i]; }
function m0(x: string[] | RegExpMatchArray): string { return x[0]; }
function mi(x: string[] | RegExpMatchArray, i: number): string { return x[i]; }
function d0(x: string[] | { [k: number]: string }): string { return x[0]; }
function di(x: string[] | { [k: number]: string }, i: number): string { return x[i]; }
function b0(x: Uint8Array | { [k: number]: number }, i: number): number { return x[i]; }
function s0(x: string | number[] | Uint8Array, i: number): string | number { return x[i]; }
function p0(o: string | { [n: number]: string }, i: number): string { return o[i]; }
function main(): number {
  const bytes = new Uint8Array([7, 8]);
  if (r0([5, 6]) !== 5) { return 1; }
  if (r0(bytes) !== 7) { return 2; }
  if (ri([5, 6], 1) !== 6) { return 3; }
  if (ri(bytes, 1) !== 8) { return 4; }
  const m = "ab".match(/(a)(b)/)!;
  if (m0(m) !== "ab") { return 5; }
  if (m0(["p"]) !== "p") { return 6; }
  if (mi(m, 2) !== "b") { return 7; }
  if (mi(["p", "q"], 1) !== "q") { return 8; }
  if (d0(["s"]) !== "s") { return 9; }
  if (d0({ 0: "t" }) !== "t") { return 10; }
  if (di(["s", "u"], 1) !== "u") { return 11; }
  if (di({ 1: "v" }, 1) !== "v") { return 12; }
  if (b0(bytes, 1) !== 8) { return 13; }
  if (b0({ 1: 9 }, 1) !== 9) { return 14; }
  const rs: { [k: number]: number }[] = [[3, 4]];
  if (b0(rs[0], 1) !== 4) { return 15; }
  if (s0("xy", 1) !== "y") { return 16; }
  if (s0([1, 2], 1) !== 2) { return 17; }
  if (s0(bytes, 0) !== 7) { return 18; }
  const xs: { [n: number]: string }[] = [["x", "y"]];
  if (p0(xs[0], 0) !== "x") { return 19; }
  if (p0("ab", 1) !== "b") { return 20; }
  if (p0({ 2: "z" }, 2) !== "z") { return 21; }
  const bs: { [k: number]: number }[] = [bytes];
  if (b0(bs[0], 0) !== 7) { return 22; }
  return 0;
}
