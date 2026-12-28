// result: 0
// An array, a tuple, a `Set`, a `Map`, a string and a byte array at the
// prelude's `Iterable<T>` (row `named-iterator-protocol`, INT-186: I-769), and
// a `Map`'s entries and an aliased read-only view of a `Map` at a wider type
// (row `array-invariance`: I-818): each place a value may stand at, the type
// argument inferred, and the type that the context gives a call's array.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function count(xs: Iterable<number>): number {
  return [...xs].length;
}
function joined(xs: Iterable<number | string>): string {
  let out = "";
  for (const x of xs) {
    out += `${x};`;
  }
  return out;
}
function listed<T>(xs: Iterable<T>): T[] {
  const out: T[] = [];
  for (const x of xs) {
    out.push(x);
  }
  return out;
}
function bounded<T extends Iterable<number>>(xs: T): T {
  return xs;
}
function either(first: boolean): Iterable<number> {
  return first ? [1] : new Set<number>([2, 3]);
}
function pairs(m: ReadonlyMap<string, number>): Iterable<[string, number | string]> {
  return m;
}
class Bag<T> {
  items: T[] = [];
  source: Iterable<T>;
  constructor(xs: Iterable<T>) {
    this.source = xs;
    for (const x of xs) {
      this.items.push(x);
    }
  }
}
abstract class Source {
  abstract all(): Iterable<number>;
  sum(): number {
    let total = 0;
    for (const x of this.all()) {
      total += x;
    }
    return total;
  }
}
class Listed extends Source {
  all(): number[] {
    return [1, 2];
  }
}
class Unique extends Source {
  all(): Set<number> {
    return new Set<number>([4]);
  }
}
interface Held {
  xs: Iterable<number>;
  more?: Iterable<number>;
}
function every(...all: Iterable<number>[]): number {
  let total = 0;
  for (const xs of all) {
    for (const x of xs) {
      total += x;
    }
  }
  return total;
}
function main(): number {
  // I-769.
  check(count([1]) === 1, "I-769's program");
  const numbers: number[] = [1, 2];
  const tuple: readonly [number, string] = [7, "t"];
  check(joined(numbers) === "1;2;", "an array at a wider element");
  check(joined(tuple) === "7;t;" && joined([]) === "", "a tuple, an empty literal");
  check(joined(new Set<number>([1, 2])) === "1;2;", "a Set");
  check(joined("ab") === "a;b;", "a string");
  check(joined(new Uint8Array([5])) === "5;", "a byte array");
  check(joined([3, 4].filter((x) => x > 3)) === "4;", "what a method makes");
  // I-818.
  const m = new Map<string, number>([["a", 1]]);
  let entries = "";
  for (const [k, v] of pairs(m)) {
    entries += `${k}${v}`;
  }
  check(entries === "a1", "a Map's entries at a wider tuple");
  const widened: Iterator<[string, number | string]> = m.entries();
  check(widened.next().done === false, "a Map's entries() at a wider tuple");
  let view: ReadonlyMap<string, number | string>;
  const same = (view = m);
  check(view.get("a") === 1 && same.size === 1, "a ReadonlyMap in an aliased run");
  let set: ReadonlySet<number | string>;
  const sameSet = (set = new Set<number>([1]));
  check(set.has(1) && sameSet.size === 1, "a ReadonlySet in an aliased run");
  // Inference, both ways.
  const strings = listed(["a", "b"]);
  strings.push("c");
  check(strings.join("") === "abc", "the element inferred of an array");
  check(listed(tuple).length === 2 && listed(m).length === 1, "of a tuple and of a Map");
  const keyed: Iterable<[string, number]> = ["a", "b"].map((x, i) => [x, i]);
  check(new Map<string, number>(keyed).get("b") === 1, "a callback's tuple by the context");
  const letters: Iterable<"x" | "y"> = [1].map(() => "x");
  check([...letters].join("") === "x", "a callback's literal by the context");
  // Places.
  check(count(bounded(numbers)) === 2, "a type parameter's bound");
  check(count(either(true)) === 1 && count(either(false)) === 2, "a result");
  check(new Bag("abc").items.length + new Bag(numbers).items.length === 5, "a constructor's");
  check(count(new Bag<number>(numbers).source) === 2, "a field");
  check(new Listed().sum() === 3 && new Unique().sum() === 4, "an override's result");
  const held: Held = { xs: numbers };
  numbers.push(3);
  check(count(held.xs) === 3 && count(held.more ?? []) === 0, "a member, which is the array");
  held.xs = new Set<number>([9]);
  check(count(held.xs) === 1, "a member written");
  check(every([1], new Set<number>([2]), numbers) === 9, "a rest parameter");
  const nested: Iterable<Iterable<number>> = [[1, 2], new Set<number>([3])];
  let total = 0;
  for (const xs of nested) {
    total += count(xs);
  }
  check(total === 3, "an Iterable of Iterables");
  // The run-time test of a stored value takes each container.
  const byKey: Record<string, Iterable<number | string>> = { a: [1], b: "xy", c: new Set<string>(["q"]), d: tuple };
  let stored = "";
  for (const key of Object.keys(byKey)) {
    stored += joined(byKey[key]);
  }
  check(stored === "1;x;y;q;7;t;", "values read from a record");
  const lists: Record<string, Iterable<number>[]> = { a: [[1], new Set<number>([2])] };
  check(every(...lists["a"]) === 3, "nested in an array of a record");
  // What takes an `Iterable` of the library's.
  const e: Iterable<number> = [3, 1, 3];
  check(Array.from(e).length === 3 && new Set<number>(e).size === 2 && Math.max(...e) === 3, "the library's");
  // An iterator held there, by what reads it as the library does.
  const iterator: Iterable<number> = [1, 2].values();
  check([...iterator].length === 2, "a spread of an iterator at an Iterable");
  return failures;
}
