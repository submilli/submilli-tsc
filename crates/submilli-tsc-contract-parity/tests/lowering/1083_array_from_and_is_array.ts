// result: 3 n1,n2 0,2,4 3 k 1|1,2|s1,s2|2 1 0 x,y a,b|2 a a1|1|-1|a+b|c|1|true
// `Array.from` by its three signatures and `Array.isArray` of an `unknown`
// (INT-160, SUB-2694; row `array-api`): the array of a source with no mapper
// has the source's element type, an optional mapper's either.
class Counted extends Map<string, number> { override get(k: string): number | undefined { return (super.get(k) ?? 0) + 1; } }
function sources(): string {
  const a: number[] = Array.from(new Set([1, 2]));
  const b: string[] = Array.from([1, 2], (n) => `n${n}`);
  const c = Array.from({ length: 3 }, (_, i) => i * 2);
  const d = Array.from("hey");
  const e = Array.from(new Map([["k", 1]]));
  const f = Array.from(new Map([["k", 1]]).values());
  return `${a[0] + a[1]} ${b.join()} ${c.join()} ${d.length} ${e[0][0]} ${f[0]}`;
}
function mapped(xs: number[], f?: (n: number) => string): (number | string)[] { return Array.from(xs, f); }
function nested(): string {
  const g = [[1, 2], [3]].map((x) => Array.from(x));
  const h: number[][] = [new Set([1])].map((s) => Array.from(s));
  const d = Array.from({ length: 2 }, () => new Array<number>());
  d[0].push(1);
  return `${g[0].length} ${h[0][0]} ${d[1].length} ${Array.from<string>("xy").join()} ${Array["from"]("ab").join()}`;
}
function counted(): string {
  const m = new Counted();
  m.set("a", 1);
  return `${m.get("a")} ${Array.from(m.keys()).join()} ${Array.from(m, ([k, v]) => k + String(v)).join()}`;
}
function unknowns(v: unknown): number { return Array.isArray(v) ? v.length : -1; }
function text(v: string | string[]): string { return Array.isArray(v) ? v.join("+") : v; }
function main(): string {
  return [
    sources(), mapped([1, 2]).join(), mapped([1, 2], (n) => "s" + String(n)).join(), nested(), counted(),
    unknowns([1]), unknowns({}), text(["a", "b"]), text("c"),
    [[1], 2, "x"].filter(Array.isArray).length, [1, [2]].some((x) => Array.isArray(x)),
  ].join("|");
}
