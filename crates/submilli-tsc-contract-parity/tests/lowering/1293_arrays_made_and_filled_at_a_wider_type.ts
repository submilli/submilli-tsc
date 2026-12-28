// result: x,2|x,0|[null,0]|[null,0]|[[null,0],[0,0]]|[null,"b"]a|x,3,3|[{"v":null},{"v":"b"}]|[{"v":null},{"v":null}]|[{"v":null},{"v":null}]a|a,a|7,7|RangeError|a,b|[null,"a"]
// An array that `new Array` makes, or that `fill` or `copyWithin` gives
// back, at a wider element type, written through it (PRF-065); and the
// constructor at type arguments of its own.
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
function main(): string {
  return [
    constructed(), filled(), passed(returned()), passed(row()), grid(), spread(), chained(), objects(), shared(), replaced(),
    new (Array<string>)(2).fill("a").join(), (new ((Array)<number>)(2) as number[])["fill"](7).join(), invalid(),
    new (Array<string>)("a", "b").join(), instantiated(),
  ].join("|");
}
