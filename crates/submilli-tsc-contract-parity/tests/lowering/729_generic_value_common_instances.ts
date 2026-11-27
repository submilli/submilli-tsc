// result: 0
// A generic function value at a union of function types it fits more than
// one member of (INT-083, I-412, D-485): where TypeScript instantiates it
// at the same type arguments at each, that instance (a parameter's union,
// a rest union's view, two equal members); passed into one member of a
// rest parameter's union, the instance at that member's element (after a
// spread at a fixed position too).
const id = <T,>(x: T): T => x;
const len = <T,>(x: T): number => String(x).length;
function h(f: ((x: number) => number) | ((x: number) => number | string)): string { return String(f(3)); }
function v(...xs: ["a", (x: number) => number] | ["b", (x: number) => number | string]): string { return xs[0] + String(xs[1](4)); }
function eq(...xs: ["a", (x: number) => number] | ["b", (x: number) => number]): number { return xs[1](5); }
function one(...xs: ["a", (x: number) => number] | ["b", (x: string) => string]): number { return xs[0] === "a" ? xs[1](3) : xs[1]("st").length; }
function gen<U>(...xs: ["a", (x: number) => number, U] | ["b", (x: string) => string, U]): number { return xs[0] === "a" ? xs[1](6) : xs[1]("s").length; }
function onef(a: number, ...xs: ["a", (x: number) => number] | ["b", (x: string) => string]): number { return xs[0] === "a" ? xs[1](a) : xs[1]("st").length; }
function nums(f: ((x: number) => number) | ((x: string) => number)): number { return 0; }
function key(k: "a" | "b"): "a" | "b" { return k; }
function main(): number {
  if (h(id) !== "3") return 1;
  if (v(key("a"), id) + v(key("b"), id) !== "a4b4") return 2;
  if (eq(key("b"), id) !== 5) return 3;
  if (one("a", id) !== 3 || one("b", id) !== 2) return 4;
  if (one("a", (id)) !== 3) return 5;
  if (gen("a", id, 1) !== 6 || gen("b", id, true) !== 1) return 6;
  if (h(len) !== "1") return 7;
  const p: [number] = [1];
  if (onef(...p, "a", id) !== 1) return 8;
  return 0;
}
