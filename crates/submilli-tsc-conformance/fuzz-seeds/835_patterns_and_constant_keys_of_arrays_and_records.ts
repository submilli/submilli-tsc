// result: 0
// A pattern's read by a numeric name or a computed key, and an element by
// a constant key, of an array beside a record type (INT-120).
function pc(w: string[] | Record<number, string>): string { const { "1": c } = w; return `${c}`; }
function pi(u: number[] | Record<number, number>, i: number): number { const { [i]: c } = u; return c; }
function rk(u: { [k: number]: string } | number[], k: 0): unknown { return u[k]; }
function main(): number {
  if (pc(["a", "b"]) !== "b") { return 1; }
  if (pc({ 1: "c" }) !== "c") { return 2; }
  const held: Record<number, string>[] = [["x", "y"]];
  if (pc(held[0]) !== "y") { return 3; }
  if (pi([4, 5], 1) !== 5) { return 4; }
  if (pi({ 2: 6 }, 2) !== 6) { return 5; }
  if (rk([9], 0) !== 9) { return 8; }
  if (rk({ 0: "z" }, 0) !== "z") { return 9; }
  return 0;
}
