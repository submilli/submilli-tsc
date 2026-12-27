// result: 1,0,n,1,0,1,0,q,n,none,null,A,n,3,s,1,-
// `x === y` of two object types that the one object may have both of (row
// `narrowing-equality-overlap`, O-253): the equal branch keeps the object, and
// its reads are of the value that is there. What TypeScript leaves out where
// no object is of both, and the repair of a test of the member itself, stay.
// PRF-052.
type P = { a: number };
type Q = { b: number };
function tell(x: P | undefined, y: Q | undefined): string {
  if (x === y) { return x === undefined ? "0" : "1"; }
  return "n";
}
function bound<T extends P>(x: T | null, y: Q | null): string {
  if (x === y) { return x === null ? "0" : String(x.a); }
  return "n";
}
class Box<T> { constructor(readonly v: T) {} }
function boxed(x: Box<P> | null, y: Box<Q> | null): string {
  if (x === y) { return x === null ? "0" : String(x.v.a); }
  return "n";
}
type User = { name: string };
type Item = { title: string };
function selected(s: User | Item | null, u: User): string {
  if (s === u) { return s.name; }
  return "n";
}
type Circle = { kind: "circle"; r: number };
type Square = { kind: "square"; s: number };
function kinds(x: Circle | null, y: Square | null): string {
  if (x === y) { const none: null = x; return String(none); }
  return "none";
}
class Named { constructor(readonly name: string) {} }
function own(x: Named | string, y: number[] | string): string {
  if (x === y) {
    if (typeof x === "string") { return x.toUpperCase(); }
    return x.name;
  }
  return "n";
}
interface Sized { readonly length: number }
function sized(x: unknown, y: Sized): string {
  if (x === y) { return typeof x === "string" ? "s" : typeof x === "object" ? String(y.length) : "?"; }
  return "n";
}
function property(o: { p: P } | { p: null }, q: Q | null): string {
  if (o.p === q) { return o.p === null ? "-" : String(o.p.a); }
  return "n";
}
function main(): string {
  const both = { a: 1, b: 2 };
  const user: User = { name: "q" };
  const box = new Box<P & Q>(both);
  const list = [1, 2, 3];
  return [
    tell(both, both), tell(undefined, undefined), tell({ a: 1 }, { b: 1 }),
    bound(both, both), bound<P>(null, null), boxed(box, box), boxed(null, null),
    selected(user, user), selected(null, user),
    kinds({ kind: "circle", r: 1 }, null), kinds(null, null),
    own("a", "a"), own("a", "b"), sized(list, list), sized("ab", "ab"),
    property({ p: both }, both), property({ p: null }, null),
  ].join(",");
}
