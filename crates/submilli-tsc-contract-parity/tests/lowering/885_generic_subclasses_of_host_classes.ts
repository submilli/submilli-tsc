// result: 0
// Generic, static, abstract and deeper subclasses of the classes the host
// makes the objects of (INT-071, D-732): a class of a type parameter over
// `Set<T>` and `Map<string, V>`, a class extending such a class, an
// abstract class between, `Temporal.PlainDate` and `TextDecoder` as
// bases, the instances in unions and behind an interface.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Bag<T> extends Set<T> {
  adds = 0;
  override add(v: T): Set<T> {
    this.adds = this.adds + 1;
    return super.add(v);
  }
  static of<U>(v: U): Bag<U> {
    const b = new Bag<U>();
    b.add(v);
    return b;
  }
}
class Dict<V> extends Map<string, V> {
  static made = 0;
  constructor(entries?: [string, V][]) {
    super(entries);
    Dict.made = Dict.made + 1;
  }
  first(): V | undefined {
    for (const [, v] of this) {
      return v;
    }
    return undefined;
  }
}
class Deep extends Dict<number> {
  total(): number {
    let n = 0;
    this.forEach((v: number) => {
      n = n + v;
    });
    return n;
  }
}
abstract class Named extends Map<string, string> {
  abstract label(): string;
  describe(): string {
    return this.label() + this.size;
  }
}
class Real extends Named {
  label(): string {
    return "real";
  }
}
interface Sized {
  // (PRF-020, D-933) readonly: a `Map`'s `size` is a getter alone
  // (`readonly-member-view`).
  readonly size: number;
}
class Day extends Temporal.PlainDate {
  next(): number {
    return this.day + 1;
  }
}
// (A namespace's class by a literal key, as TypeScript reads it.)
class Keyed extends Temporal["PlainDate"] {
  twice(): number {
    return this.year * 2;
  }
}
class Dec extends TextDecoder {
  text(b: Uint8Array): string {
    return this.decode(b);
  }
}
function sizeOf(s: Sized): number {
  return s.size;
}
function which(x: Bag<number> | Dict<number> | number[]): string {
  if (x instanceof Bag) {
    return "bag";
  }
  if (x instanceof Dict) {
    return "dict";
  }
  return "array";
}
function either(x: Bag<number> | Deep): number {
  return x.size;
}
function main(): number {
  const b = new Bag<number>();
  b.add(1);
  b.add(1);
  check(b.size === 1, 1);
  check(b.adds === 2, 2);
  check(Bag.of("x").has("x"), 3);
  const d = new Dict<number>([["a", 4]]);
  check(d.first() === 4, 4);
  check(Dict.made === 1, 5);
  const deep = new Deep([["a", 1], ["b", 2]]);
  check(deep.total() === 3, 6);
  check(deep instanceof Dict, 7);
  check(deep instanceof Map, 8);
  check(new Real().describe() === "real0", 9);
  check(sizeOf(deep) === 2, 10);
  check(which(b) === "bag", 11);
  check(which(d) === "dict", 12);
  check(which([1]) === "array", 13);
  check(either(b) === 1, 14);
  check(either(deep) === 2, 15);
  const day = new Day(2020, 1, 5);
  check(day.next() === 6, 16);
  check(day instanceof Temporal.PlainDate, 17);
  const keyed: unknown = new Keyed(2020, 1, 5);
  check(keyed instanceof Temporal["PlainDate"] && !(keyed instanceof Temporal["PlainTime"]), 30);
  check(keyed instanceof Keyed && keyed.twice() === 4040, 31);
  check(new Dec().text(new TextEncoder().encode("hi")) === "hi", 18);
  const u: unknown = deep;
  check(u instanceof Deep, 19);
  const cast = u as Deep;
  check(cast.size === 2, 20);
  check([...b].length === 1, 21);
  check(Array.from(d.keys()).join() === "a", 22);
  const copy = new Map(deep);
  check(copy.size === 2 && !(copy instanceof Deep), 23);
  check(typeof deep === "object", 24);
  check(String(new Bag<number>()) === "[object Set]", 25);
  return failed;
}
