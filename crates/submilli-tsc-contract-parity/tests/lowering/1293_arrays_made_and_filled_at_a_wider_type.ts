// result: x,2|x,0|[null,0]|[null,0]|[[null,0],[0,0]]|[null,"b"]a|x,3,3|[{"v":null},{"v":"b"}]|[{"v":null},{"v":null}]|[{"v":null},{"v":null}]a|a,a|7,7|RangeError|a,b|[null,"a"]|0,1,1,2,3,5|[null,"X",null]|[[[0,5],[0,5]],[["y","x"],["x","x"]]]| |O|[[1,1],[[3],[3]],[{"v":1,"w":"s"},{"v":1,"w":"s"}]]|0,3,0|[[0,0],[0,0]]|22
// An array that `new Array` makes, or that `fill` or `copyWithin` gives
// back, at a wider element type, written through it (PRF-065); and the
// constructor at type arguments of its own. Then arrays of a length filled
// with no type argument, of the type of the value (row `filled-array-element`).
type V = { v: string | null };
function constructed(): string { const a: (number | string)[] = new Array(1, 2); a[0] = "x"; return a.join(); }
function filled(): string { const a: (number | string)[] = [1, 2].fill(0); a[0] = "x"; return a.join(); }
function returned(): (number | null)[] { return new Array<number>(2).fill(0); }
function row() { return new Array<number>(2).fill(0); }
function passed(a: (number | null)[]): string { a[0] = null; return JSON.stringify(a); }
function grid(): string {
  const g: (number | null)[][] = Array.from({ length: 2 }, () => new Array<number>(2).fill(0));
  g[0]![0] = null;
  return JSON.stringify(g);
}
function spread(): string {
  const s = ["a"];
  const a: (string | null)[] = new Array(...s, "b");
  a[0] = null;
  return JSON.stringify(a) + s.join();
}
function chained(): string {
  const a: (number | string)[] = [3, 1, 2].fill(0, 2).copyWithin(1, 0).sort();
  a[0] = "x";
  return a.join();
}
function objects(): string {
  const a: V[] = new Array({ v: "a" }, { v: "b" });
  a[0]!.v = null;
  return JSON.stringify(a);
}
function shared(): string {
  const a: V[] = new Array<{ v: string }>(2).fill({ v: "a" });
  a[0]!.v = null;
  return JSON.stringify(a);
}
function replaced(): string {
  const o = { v: "a" };
  const a: V[] = [o, o].fill({ v: "b" });
  a[0]!.v = null;
  return JSON.stringify(a) + o.v;
}
function invalid(): string {
  try { return new (Array<string>)(-1).fill("a").join(); } catch (e) { return e instanceof RangeError ? "RangeError" : "other"; }
}
function instantiated(): string {
  const a: (string | null)[] = new (Array<string>)(2).fill("a");
  a[0] = null;
  return JSON.stringify(a);
}
function table(n: number): string {
  const dp = new Array(n).fill(0);
  dp[1] = dp[0]! + 1;
  for (let i = 2; i < n; i++) dp[i] = dp[i - 1]! + dp[i - 2]!;
  return dp.join();
}
function board(): string {
  const cells: ("X" | "O" | null)[] = new Array(3).fill(null);
  cells[1] = "X";
  return JSON.stringify(cells);
}
function rows(): string {
  const one = new Array(2).fill(new Array(2).fill(0));
  one[0]![1] = 5;
  const each = new Array(2).fill(0).map(() => new Array(2).fill("x"));
  each[0]![0] = "y";
  return JSON.stringify([one, each]);
}
class Game { cells = new Array(2).fill(" "); play(i: number): string { this.cells[i] = "O"; return this.cells.join("|"); } }
function lists(): string {
  const byKey = new Map<string, number[]>();
  byKey.set("a", new Array(2).fill(1));
  const shared: number[][] = new Array(2).fill([]);
  shared[0]!.push(3);
  const objects = new Array(2).fill({ v: 1, w: null as string | null });
  objects[0]!.w = "s";
  return JSON.stringify([byKey.get("a"), shared, objects]);
}
function turns(): string {
  let row = new Array(3).fill(0);
  for (let i = 0; i < 3; i++) { const next = new Array(3).fill(row[0]); next[1] = row[1]! + 1; row = next; }
  return row.join();
}
function build(d: number) { if (d === 0) return new Array(2).fill(0); const p = new Array(2).fill(build(d - 1)); return p; }
function functions(): string {
  let count = 0;
  const f = new Array(2).fill(() => ++count);
  f[0]!();
  return String(f[1]!()) + new Array(2).fill(true).filter(Boolean).length;
}
function main(): string {
  return [
    constructed(), filled(), passed(returned()), passed(row()), grid(), spread(), chained(), objects(), shared(), replaced(),
    new (Array<string>)(2).fill("a").join(), (new ((Array)<number>)(2) as number[])["fill"](7).join(), invalid(),
    new (Array<string>)("a", "b").join(), instantiated(),
    table(6), board(), rows(), new Game().play(1), lists(), turns(), JSON.stringify(build(1)), functions(),
  ].join("|");
}
