// result: none|none|a;none|none|a;none|none|a;none|none|a;none|none|a;0|0|1;0|0|1;none|none|a;none|none|a;none|none|a;none|none|a;none|none|A;u|null|a;none|none|a;0|0|1;none|none|yB;none|none|a;none|none|c;none|none|a;T|null|a;n|a|b;undefined|s|number
// A `?.` on a read that finds no value, where the read's type names `null`
// and no `undefined` (I-3569, INT-604): it takes the missing value as it
// takes `null`. Each form with no value, a `null` and a value there: an
// element, a key, a list in a field, a local that holds the read, a pattern's
// local, tests, later steps of a chain, calls, and a value of a type
// parameter bound by a union, as upstream's
// `constraint_chain_union_bound.ts`. Then a place that has no room for
// `undefined`, which still throws, and a read tested again past a test of it
// that says nothing of a missing value.
interface N {
  name: string;
  xs: (string | null)[];
  next: N | null;
}
type Shape = { kind: "a"; x: number } | { kind: "b"; y: string };
class M {
  v(): string {
    return "a";
  }
}
class Bag<T extends N | null> {
  xs: T[] = [];
  first(): string {
    return this.xs[0]?.name ?? "none";
  }
}
const a: N = { name: "a", xs: ["a"], next: null };

function element(xs: (N | null)[]): string {
  return xs[0]?.name ?? "none";
}
function key(r: Record<string, N | null>): string {
  return r["k"]?.name ?? "none";
}
function field(o: { xs: (N | null)[] }): string {
  return o.xs[0]?.name ?? "none";
}
function local(xs: (N | null)[]): string {
  const x = xs[0];
  return x?.name ?? "none";
}
function pattern(xs: (N | null)[]): string {
  const [x] = xs;
  return x?.name ?? "none";
}
function test(xs: (N | null)[]): number {
  if (xs[0]?.name === "a") {
    return 1;
  }
  return 0;
}
function loop(xs: (N | null)[]): number {
  let i = 0;
  while (xs[i]?.name) {
    i++;
  }
  return i;
}
function written(xs: (N | null)[]): string {
  const name: string | undefined = xs[0]?.name;
  return name === undefined ? "none" : name;
}
function result(xs: (N | null)[]): string | undefined {
  return xs[0]?.name;
}
function nested(xs: (N | null)[][]): string {
  return xs[0]?.[0]?.name ?? "none";
}
function method(xs: (M | null)[]): string {
  return xs[0]?.v() ?? "none";
}
function step(o: N | null): string {
  return o?.xs[0]?.toUpperCase() ?? "none";
}
function narrowed(xs: (N | null)[]): string {
  const x = xs[0];
  if (x !== null) {
    return x?.name ?? "u";
  }
  return "null";
}
function bound<T extends N | null>(xs: T[]): string {
  return xs[0]?.name ?? "none";
}
function boundLocal<T extends N | null>(xs: T[]): number {
  const x = xs[0];
  return x?.name === "a" ? 1 : 0;
}
function union<T extends Shape | null>(xs: T[]): string {
  const kind = xs[0]?.kind;
  return kind === undefined ? "none" : kind === "b" ? "yB" : "A";
}
function bag(xs: (N | null)[]): string {
  const held = new Bag<N | null>();
  held.xs = xs;
  return held.first();
}
function called<T extends (() => string) | null>(xs: T[]): string {
  return xs[0]?.() ?? "none";
}
function boundKey<T extends N | null>(r: Record<string, T>): string {
  return r["k"]?.name ?? "none";
}
function plain(xs: (N | null)[]): string {
  try {
    const one: N | null = xs[0];
    return one === null ? "null" : one.name;
  } catch {
    return "T";
  }
}

function again(r: Record<string, "a" | "b">): string {
  if (r["k"] === "a") {
    return "a";
  }
  return r["k"] === "b" ? "b" : "n";
}
function typed(r: Record<string, string | number>): string {
  if (typeof r["k"] === "string") {
    return "s";
  }
  return typeof r["k"];
}

function main(): string {
  const shape: Shape = { kind: "b", y: "q" };
  const lists = (f: (xs: (N | null)[]) => string | number): string => [f([]), f([null]), f([a])].join("|");
  return [
    lists(element),
    [key({}), key({ k: null }), key({ k: a })].join("|"),
    lists((xs) => field({ xs })),
    lists(local),
    lists(pattern),
    lists(test),
    lists(loop),
    lists(written),
    lists((xs) => result(xs) ?? "none"),
    [nested([]), nested([[null]]), nested([[a]])].join("|"),
    [method([]), method([null]), method([new M()])].join("|"),
    [step(null), step({ ...a, xs: [] }), step(a)].join("|"),
    lists(narrowed),
    lists((xs) => bound(xs)),
    lists((xs) => boundLocal(xs)),
    [union([]), union([null]), union([shape])].join("|"),
    lists(bag),
    [called([]), called([null]), called([() => "c"])].join("|"),
    [boundKey({}), boundKey({ k: null }), boundKey({ k: a })].join("|"),
    lists(plain),
    [again({}), again({ k: "a" }), again({ k: "b" })].join("|"),
    [typed({}), typed({ k: "x" }), typed({ k: 1 })].join("|"),
  ].join(";");
}
