// result: 0
// In a function whose result is inferred, an equality of mapped types keeps
// the object both may be (PRF-111, I-1259), and a `case` that writes by a key
// not told yet the types of what it may write (I-1198).
type K = { a: number; k: string };
type L = { b: number; k: string };
interface R {
  a: string | null;
  b: string | null;
  q: string | null;
}
const early = equal(undefined, undefined);
function equal(x: Readonly<K> | undefined, y: Readonly<L> | undefined) {
  if (x === y) {
    return x === undefined ? "none" : x.k;
  }
  return "other";
}
function pick(): "q" {
  return "q";
}
function size(o: R, n: number) {
  if (o.q) {
    const k: "q" = pick();
    switch (n) {
      case (o[k] = null, 1):
        break;
    }
    return o.q;
  }
  return "";
}
function key(o: R) {
  return other(o, 1) ? ("q" as const) : ("b" as const);
}
function other(o: R, n: number): string | null {
  if (o.q && n > 1) {
    const k = key(o);
    switch (n) {
      case (o[k] = null, 1):
        break;
    }
    return o.q;
  }
  return o.q;
}
function main(): number {
  const o = { a: 1, b: 2, k: "k" };
  if (early !== "none" || equal(o, o) !== "k" || equal(o, { b: 1, k: "z" }) !== "other") return 1;
  if (size({ a: null, b: null, q: "x" }, 1) !== null) return 2;
  if (size({ a: null, b: null, q: "" }, 1) !== "") return 3;
  if (other({ a: null, b: null, q: "x" }, 2) !== null) return 4;
  return 0;
}
