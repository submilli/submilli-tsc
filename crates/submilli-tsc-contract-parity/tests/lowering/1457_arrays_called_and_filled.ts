// result: 0,2,0;0,1,1,2;6;1,0,0;1,1 2,2,2 3;9,0,0;0,0,0;1,1,1;["x",0][true,null][null,"X",null];x,2;[[[0,5],[0,5]],[[0,0],[7,0]],[[3,0],[1,1]]]; |O| ;[{"v":1,"w":"s"},{"v":1,"w":"s"}];2;0,3,0;[[0,0],[0,0]];2,3,5,7,11,13,17,19;ababab--
// `Array(n).fill(v)`, without `new` and with no type argument, whose elements
// are of the type of `v` (row `filled-array-call`, O-885, PRF-321): the uses of
// I-3056, then those of `new Array(n).fill(v)` (`1293_…`).
function placed(): string { const xs: number[] = Array(3).fill(0); xs[1] = 2; return xs.join(); }
function counted(): string {
  const dp = Array(4).fill(0);
  dp[1] = dp[0] + 1;
  for (let i = 2; i < 4; i++) dp[i] = dp[i - 1] + dp[i - 2];
  return dp.join();
}
function total(xs: number[]): number { return xs.reduce((a, b) => a + b, 0); }
function spread(): string { const xs: number[] = [1, ...Array(2).fill(0)]; return xs.join(); }
function used(): string {
  const a = Array(3).fill(1);
  const b: number[] = a.slice(1);
  const c: number[] = a.map((x) => x + 1);
  let sum = 0;
  for (const x of a) { const n: number = x; sum += n; }
  return `${b.join()} ${c.join()} ${sum}`;
}
function joined(): string { const xs: number[] = [9].concat(Array(2).fill(0)); return xs.join(); }
function chosen(b: boolean): number[] { return b ? Array(3).fill(0) : []; }
function twice(): string { const xs: number[] = Array(3).fill(0).fill(1); return xs.join(); }
function wider(): string {
  const a: (number | string)[] = Array(2).fill(0);
  a[0] = "x";
  const u: unknown[] = Array(2).fill(true);
  u[1] = null;
  const cells: ("X" | "O" | null)[] = Array(3).fill(null);
  cells[1] = "X";
  return JSON.stringify(a) + JSON.stringify(u) + JSON.stringify(cells);
}
function elements(): string { const a: (number | string)[] = Array(1, 2); a[0] = "x"; return a.join(); }
function grids(): string {
  const one = Array(2).fill(Array(2).fill(0));
  one[0]![1] = 5;
  const each: number[][] = Array.from({ length: 2 }, () => Array(2).fill(0));
  each[1]![0] = 7;
  const mapped = Array(2).fill(null).map((_, i) => Array(2).fill(i));
  mapped[0]![0] = 3;
  return JSON.stringify([one, each, mapped]);
}
class Game { cells = Array(3).fill(" "); play(i: number): string { this.cells[i] = "O"; return this.cells.join("|"); } }
function objects(): string {
  const shared = Array(2).fill({ v: 1, w: null as string | null });
  shared[0]!.w = "s";
  return JSON.stringify(shared);
}
function functions(): string { let n = 0; const f = Array(2).fill(() => ++n); f[0]!(); return String(f[1]!()); }
function turns(): string {
  let row = Array(3).fill(0);
  for (let i = 0; i < 3; i++) { const next = Array(3).fill(row[0]); next[1] = row[1]! + 1; row = next; }
  return row.join();
}
function build(d: number) { if (d === 0) return Array(2).fill(0); const p = Array(2).fill(build(d - 1)); return p; }
function sieve(n: number): string {
  const prime = Array(n + 1).fill(true);
  prime[0] = prime[1] = false;
  for (let i = 2; i * i <= n; i++) if (prime[i]) for (let j = i * i; j <= n; j += i) prime[j] = false;
  return prime.map((p, i) => (p ? i : -1)).filter((i) => i > 0).join();
}
function repeated(): string { return Array(3).fill("ab").join("") + (Array)(2)["fill"]("-").join(""); }
function main(): string {
  return [
    placed(), counted(), total(Array(3).fill(2)), spread(), used(), joined(), chosen(true).join(), twice(), wider(),
    elements(), grids(), new Game().play(1), objects(), functions(), turns(), JSON.stringify(build(1)), sieve(20), repeated(),
  ].join(";");
}
