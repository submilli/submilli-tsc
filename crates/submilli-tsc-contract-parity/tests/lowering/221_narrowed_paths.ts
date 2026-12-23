// result: 0
// The narrowing of property paths (INT-030): each read the flow walk
// narrowed is the plain read at its declared type, cast to the narrowed
// one, of the reference's path. (An element is held in a `const` first:
// row `stable-predicate-reference`, PRF-028.)
type Inner = { n: number | null };
type Box = { v: number | string; o?: Inner; tag?: string };
type Shape = { kind: "c"; r: number } | { kind: "s"; side: number };
function area(holder: { s: Shape }): number {
  if (holder.s.kind === "c") {
    return holder.s.r * 2;
  }
  return holder.s.side;
}
function sumTuple(t: [number | null, string | number]): number {
  let total = 0;
  const [first, second] = t;
  if (first !== null) {
    total = total + first;
  }
  if (typeof second === "number") {
    total = total + second;
  }
  return total;
}
function byKey(r: Record<string, number | undefined>): number {
  const k = "a";
  if (r[k] !== undefined) {
    return r[k] + 1;
  }
  return -1;
}
function nested(b: Box): number {
  if (b.o !== undefined && b.o.n !== null) {
    return b.o.n;
  }
  return -1;
}
function viaIn(x: { a: number } | { b: string }): number {
  const h = { x: x };
  if ("a" in h.x) {
    return h.x.a;
  }
  return 0;
}
function main(): number {
  const b: Box = { v: 1, o: { n: 2 } };
  if (typeof b.v === "number") {
    if (b.v + 1 !== 2) return 1;
  }
  if (nested(b) !== 2) return 2;
  if (nested({ v: "s" }) !== -1) return 3;
  if (sumTuple([3, 4]) !== 7) return 4;
  if (sumTuple([null, "x"]) !== 0) return 5;
  if (byKey({ a: 4 }) !== 5) return 6;
  if (byKey({}) !== -1) return 7;
  if (area({ s: { kind: "c", r: 3 } }) !== 6) return 8;
  if (area({ s: { kind: "s", side: 5 } }) !== 5) return 9;
  if (viaIn({ a: 9 }) !== 9) return 10;
  if (viaIn({ b: "z" }) !== 0) return 11;
  if (b.tag !== undefined) return 12;
  const xs: (number | null)[] = [7, null];
  const x = xs[0]!;
  if (x !== null) {
    if (x * 2 !== 14) return 13;
  }
  return 0;
}
