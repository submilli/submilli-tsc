// result: 0
// A pattern's circular read at the places INT-095 decides by TypeScript's
// criterion (I-461): an element's key (a read, an optional chain's, an
// assignment's target, a callee's), `instanceof`, a spread argument (of an
// array, of a tuple, into a rest parameter of a union of tuples), a
// computed key, a callable condition, an update (of the read, of an element
// by it) and a `delete`. Each read is the plain read of its slot.
function id<T>(x: T): T {
  return x;
}
function count(...xs: string[]): number {
  return xs.length;
}
function pair(a?: number, b?: number): number {
  return (a ?? 0) * 10 + (b ?? 0);
}
const o: { [k: string]: number } = { a: 1, b: 2 };
const tup: (number | string)[] = [7, "x"];
const maybe: { [k: string]: number } | undefined = o;
const calls: Record<string, () => number> = { a: () => 4 };
const w: { [k: string]: number } = {};
const [k1, e1 = id(o[k1])] = id(["b"]);
const [k2, e2 = id(tup[k2])] = id([0 as const]);
const [k3, e3 = id(maybe?.[k3])] = id(["a"]);
const [k4, e4 = id(calls[k4]())] = id(["a"]);
const [k5, e5 = id((w[k5] = 8))] = id(["q"]);
const [v1, i1 = id(v1 instanceof Error)] = id([new Error("m") as Error | string]);
const [v2, i2 = id(v2 instanceof Error)] = id(["s" as Error | string]);
const [a1, s1 = id(count(...a1))] = id([["a", "b", "c"]]);
const [a2, s2 = id(pair(...a2))] = id([[4, 9] as [number, number]]);
const [a3, s3 = id(pair(...a3))] = id([[5] as [number]]);
const [c1, l1 = id({ [c1]: 1 })] = id(["z"]);
const [c2, l2 = id({ [c2]: 5 })] = id([3]);
const [c3, l3 = id({ [c3]: 1, b: "x" })] = id(["c" as const]);
const [f1, t1 = id(f1 ? typeof f1 : "none")] = id([() => 1]);
let [n1, u1 = id(n1++)] = id([1]);
let [n2, u2 = id(++n2)] = id([5]);
const [d, x1 = id(delete d.k)] = id([{ k: 1 } as { k?: number }]);
const counters: { a: number; [k: string]: number } = { a: 1, b: 10 };
const [k6, p1 = id(counters[k6]++)] = id(["b"]);
const [k7, p2 = id((counters[k7] += 2))] = id(["a" as const]);
function lengthOf(...r: [number] | [number, number]): number {
  return r.length;
}
const [a4, s4 = id(lengthOf(...a4))] = id([[1, 2] as [number, number]]);
const pair12: { a: number; [k: string]: number } = { a: 1 };
const [k8, p3 = id((pair12[k8] *= 2))] = id(["a" as const]);
function main(): number {
  if (e1 !== 2) return 1;
  if (e2 !== 7) return 2;
  if (e3 !== 1) return 3;
  if (e4 !== 4) return 4;
  if (e5 !== 8 || w.q !== 8) return 5;
  if (i1 !== true) return 6;
  if (i2 !== false) return 7;
  if (s1 !== 3) return 8;
  if (s2 !== 49) return 9;
  if (s3 !== 50) return 10;
  if (Object.keys(l1).join() !== "z") return 11;
  if (l2[3] !== 5) return 12;
  if (l3.b !== "x") return 13;
  if (t1 !== "function") return 14;
  if (u1 !== 1 || n1 !== 2) return 15;
  if (u2 !== 6 || n2 !== 6) return 16;
  if (x1 !== true || d.k !== undefined) return 17;
  if (p1 !== 10 || counters.b !== 11) return 18;
  if (p2 !== 3 || counters.a !== 3) return 19;
  if (s4 !== 2) return 20;
  if (p3 !== 2 || pair12.a !== 2) return 21;
  return 0;
}
