// result: ut,r,true,false
// The `this` type of an interface, read at the interface's own type (INT-461):
// a field, an array, a parameter and a result of it, a base's member read
// through the interface that extends it, and a class that implements it.
interface Part { name: string; parent?: this; kids: this[]; }
interface Named extends Part { tag: string; }
interface Cmp { eq(o: this): boolean; me(): this; }
class P implements Cmp {
  constructor(public v: number) {}
  eq(o: this): boolean { return this.v === o.v; }
  me(): this { return this; }
}
function same<T extends Cmp>(a: T, b: T): boolean { return a.me().eq(b); }
type WithExtra = Part & { extra?: number };
function names(items: WithExtra[]): string { return items.map((x) => x.name + (x.extra ?? "")).join("/"); }
function main(): string {
  const r: Named = { name: "r", tag: "t", kids: [] };
  const k: Named = { name: "k", tag: "u", parent: r, kids: [] };
  r.kids.push(k);
  const last: Named | undefined = r.kids.at(-1);
  return [
    r.kids.map((x) => x.tag + (x.parent?.tag ?? "-")).join(), last?.parent?.name,
    same(new P(1), new P(1)), same(new P(1), new P(2)),
  ].join();
}
