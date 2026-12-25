// result: 1,2 1 a 2|no2|7|1,5 1 false|4 1 a,b true|1 true 2|1 true undefined|1a|all2|undefined undefined|2 2.0|25|3 2 1|a|2|3|1a|2
// The overloads of `filter`, `find`, `findLast` and `every` by a type guard
// (INT-160, SUB-2694; row `array-api`): a call has the type of the one
// TypeScript chose, a written, a named and an inferred guard's, through a
// union of arrays, a read-only array, an optional chain, a key of two names,
// a type parameter's elements; and that of a plain callback.
interface A { kind: "a"; v: number }
interface B { kind: "b"; w: string }
class Node1 { constructor(public v: number) {} get(): number { return this.v; } }
class Node2 { b = 1; }
type F = (n: number) => number;
function isA(x: A | B): x is A { return x.kind === "a"; }
function written(): string {
  const xs: (number | string)[] = [1, "a", 2];
  const ys: number[] = xs.filter((x): x is number => typeof x === "number");
  const f: number | undefined = xs.find((x): x is number => typeof x === "number");
  const l: string | undefined = xs.findLast((x): x is string => typeof x === "string");
  const plain = xs.filter((x) => String(x) !== "a");
  return `${ys.join()} ${f} ${l} ${plain.length}`;
}
function every(xs: (number | string)[]): string {
  if (xs.every((x): x is number => typeof x === "number")) {
    const n: number[] = xs;
    return String(n[0] + n[1]);
  }
  return "no" + String(xs.length);
}
function named(): string {
  const xs: (A | B)[] = [{ kind: "a", v: 1 }, { kind: "b", w: "x" }, { kind: "a", v: 5 }];
  return `${xs.filter(isA).map((a) => a.v).join()} ${xs.find(isA)?.v} ${xs.every(isA)}`;
}
function inferred(): string {
  const xs: (number | undefined)[] = [1, undefined, 3];
  const t: number = xs.filter((x) => x !== undefined).reduce((a, b) => a + b, 0);
  const o = [{ n: 1 }, null].filter((x) => x !== null).map((x) => x.n);
  const words: string[] = ["a", "", "b"];
  return `${t} ${o.join()} ${words.filter((x) => x).join()} ${words.every((x) => x.length < 2)}`;
}
function union(xs: string[] | number[]): string { return `${xs.filter((x) => x !== 1).length} ${xs.every((x) => !!x)} ${xs.find((x) => x === 2)}`; }
function readonly(xs: readonly (number | string)[]): string {
  if (xs.every((x): x is number => typeof x === "number")) { const n: readonly number[] = xs; return "all" + String(n.length); }
  return xs.filter((x): x is number => typeof x === "number").join() + String(xs.find((x) => typeof x === "string"));
}
function optional(xs?: (number | undefined)[]): string { return `${xs?.filter((x) => x !== undefined).length} ${xs?.find((x) => x === 2)?.toFixed(1)}`; }
function functions(): string {
  const fs: (F | undefined)[] = [(n) => n + 1, undefined];
  const g = fs.find((f) => f !== undefined);
  return String(fs.filter((f) => f !== undefined)[0](1)) + (g ? String(g(4)) : "none");
}
function classes(): string {
  const xs: (Node1 | Node2 | null)[] = [new Node1(3), new Node2(), null];
  return `${xs.filter((x) => x instanceof Node1).map((a) => a.get()).join()} ${xs.filter((x) => x !== null).length} ${xs.find((x) => x instanceof Node2)?.b}`;
}
function only<T, S extends T>(xs: T[], g: (x: T) => x is S): S[] { return xs.filter(g); }
function keyed(k: "find" | "findLast", xs: number[]): string { return String(xs[k]((x) => x > 1)); }
function boolean(xs: (string | null)[]): string { const ys = xs.filter(Boolean); return `${ys.length}${ys[0]}`; }
function main(): string {
  return [
    written(), every([1, "a"]), every([3, 4]), named(), inferred(), union([1, 2]), union(["a"]),
    readonly([1, "a"]), readonly([1, 2]), optional(), optional([1, undefined, 2]), functions(), classes(),
    only([1, "a"], (x): x is string => typeof x === "string").join(),
    keyed("find", [1, 2, 3]), keyed("findLast", [1, 2, 3]), boolean(["a", null, ""]),
    [1, 2]["filter"]((x) => x > 1).join(),
  ].join("|");
}
