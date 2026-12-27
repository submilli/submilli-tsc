// result: 0
// The writes of the elements of unions whose objects write them two ways
// (`=`, compound, updates, as a value), each after `instanceof Uint8Array`
// or `Array.isArray` (INT-120): a byte array's wraps as JavaScript's does.
// A string reaches the record by a cast (PRF-020, D-933: O-22 rejects the
// implicit view; the cast keeps the run).
// (PRF-021, D-935) union-member-write: each write is in the branch of its
// receiver's kind, after `instanceof Uint8Array` or `Array.isArray` (O-25
// rejects a write through the union); the reads are still the union's.
function w0(x: number[] | Uint8Array): void { if (x instanceof Uint8Array) { x[0] = 1; } else { x[0] = 1; } }
function wi(x: number[] | Uint8Array, i: number): void { if (x instanceof Uint8Array) { x[i] = 9; } else { x[i] = 9; } }
function ci(x: number[] | Uint8Array, i: number): void { if (x instanceof Uint8Array) { x[i] += 1; } else { x[i] += 1; } }
function ui(x: number[] | Uint8Array, i: number): number { return x instanceof Uint8Array ? x[i]++ : x[i]++; }
function pi(x: number[] | Uint8Array, i: number): number { return x instanceof Uint8Array ? ++x[i] : ++x[i]; }
function av(x: number[] | Uint8Array, i: number): number { return x instanceof Uint8Array ? (x[i] = 4) : (x[i] = 4); }
function dw(x: string[] | { [k: number]: string }, i: number): void { if (Array.isArray(x)) { x[i] = "a"; } else { x[i] = "a"; } }
function dc(x: string[] | { [k: number]: string }, i: number): void { if (Array.isArray(x)) { x[i] += "b"; } else { x[i] += "b"; } }
function mw(x: string[] | RegExpMatchArray, i: number): void { const v = x as string[]; v[i] = "w"; }
function bw(x: Uint8Array | { [k: number]: number }, i: number): void { if (x instanceof Uint8Array) { x[i] = 3; } else { x[i] = 3; } }
function rn(x: number[] | Uint8Array, i: number): number { return x[i]; }
function rs(x: string[] | { [k: number]: string }, i: number): string { return x[i]; }
function main(): number {
  const bytes = new Uint8Array([7, 8]);
  const xs = [5, 6];
  w0(xs); if (rn(xs, 0) !== 1) { return 1; }
  w0(bytes); if (rn(bytes, 0) !== 1) { return 2; }
  wi(xs, 1); if (rn(xs, 1) !== 9) { return 3; }
  wi(bytes, 1); if (rn(bytes, 1) !== 9) { return 4; }
  ci(xs, 1); if (rn(xs, 1) !== 10) { return 5; }
  ci(bytes, 1); if (rn(bytes, 1) !== 10) { return 6; }
  if (ui(xs, 1) !== 10 || rn(xs, 1) !== 11) { return 7; }
  if (ui(bytes, 1) !== 10 || rn(bytes, 1) !== 11) { return 8; }
  if (pi(xs, 0) !== 2 || rn(xs, 0) !== 2) { return 9; }
  if (pi(bytes, 0) !== 2 || rn(bytes, 0) !== 2) { return 10; }
  if (av(xs, 0) !== 4 || rn(xs, 0) !== 4) { return 11; }
  if (av(bytes, 0) !== 4 || rn(bytes, 0) !== 4) { return 12; }
  wi(bytes, 1); wi(bytes, 1);
  const big = new Uint8Array([250]);
  ci(big, 0); if (rn(big, 0) !== 251) { return 13; }
  const ss = ["p", "q"];
  dw(ss, 1); if (rs(ss, 1) !== "a") { return 14; }
  const rec: { [k: number]: string } = { 0: "r" };
  dw(rec, 0); if (rs(rec, 0) !== "a") { return 15; }
  dc(ss, 1); if (rs(ss, 1) !== "ab") { return 16; }
  dc(rec, 0); if (rs(rec, 0) !== "ab") { return 17; }
  const held: { [k: number]: string }[] = [["h"]];
  dw(held[0], 0); if (held[0][0] !== "a") { return 18; }
  let threw = false;
  // (PRF-020, D-933: O-22 rejects the implicit view; the cast keeps the run)
  try { dw("str" as unknown as { [k: number]: string }, 0); } catch (e) { threw = e instanceof TypeError; }
  if (!threw) { return 19; }
  const m = "ab".match(/(a)(b)/)!;
  mw(m, 1); if (m[1] !== "w") { return 20; }
  mw(ss, 0); if (rs(ss, 0) !== "w") { return 21; }
  bw(bytes, 0); if (rn(bytes, 0) !== 3) { return 22; }
  const nr: { [k: number]: number } = { 1: 0 };
  bw(nr, 1); if (nr[1] !== 3) { return 23; }
  const wrap = new Uint8Array([255]);
  ci(wrap, 0); if (rn(wrap, 0) !== 0) { return 24; }
  return 0;
}
