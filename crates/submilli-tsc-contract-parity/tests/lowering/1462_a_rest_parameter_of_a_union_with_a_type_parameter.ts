// result: b1qc1qd11,z12,y2a,w0undefined,2.1number,2.1string,1.0undefined,1-2-3,4c,ed,21,3a,3undefined
// A rest parameter of a union of a type parameter and a tuple, `...rest: A |
// [number]` (INT-461, D-1860): of a function type, a function, a closure and a
// method, called with each member's arguments, with none and with a spread.
type G<A extends string[]> = (x: string, ...rest: A | [number]) => string;
function each<A extends string[]>(a: A, g: (x: string, ...rest: A | [number]) => string): string {
  return g("b", ...a) + g("c", ...a) + g("d", 1);
}
function kept<A extends string[]>(x: number, ...rest: A | [number]): string {
  const r = rest;
  return x + "." + r.length + typeof r.at(0);
}
function again<A extends string[]>(a: A, ...rest: A | [number]): string {
  return rest.length < 3 ? again(a, ...a) : rest.join("-");
}
const read = <A extends string[]>(a: A, ...rest: A | [number]): string => { const [p] = rest; return String(p) + a.join(); };
class C<B extends string[]> {
  v = 0;
  m(...r: B | [number, number]): string { this.v += r.length; return this.v + String(r.at(0)); }
}
function main(): string {
  const g: G<string[]> = (x, ...r) => x + r.length + String(r.at(0));
  const c = new C<string[]>();
  return [
    each(["q"], (x, ...r) => x + r.length + String(r.at(0))), g("z", 2), g("y", "a", "b"), g("w"),
    kept(2, 3), kept<string[]>(2, "z"), kept<string[]>(1), again(["1", "2", "3"], 7),
    read(["c"], 4), read(["d"], "e", "f"), c.m(1, 2), c.m("a"), c.m(),
  ].join();
}
