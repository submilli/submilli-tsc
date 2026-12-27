// result: 0
// Programs TypeScript accepts and upstream's front end rejects, a check for each
// `Proposed` row of PRF-032 whose recommendation is to keep TypeScript's behavior
// (D-1036): upstream's fixtures of them expect the error, so none states a result.
// The programs of row `front-end-limits` are its fixtures alone, which compile in the
// `upstream` stage. The last check, of row `tuple-as-mutable-array`, is no fixture's:
// upstream accepts that program too.
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}

// front-end-grammar-gaps (`export { main }` itself would be node's second export of it)
type Guard = (x: number | string) => x is number;
const isNumber: Guard = (x): x is number => typeof x === "number";
export { isNumber };
class Counter {
  n: number = 3;
}
function grammar(guard: Guard, v: number | string): number {
  const bytes = new Uint8Array;
  return (guard(v) ? v + 1 : v.length) + bytes.length + (new Counter).n;
}

// for-init-capture
function captured(): string {
  const reads: (() => number)[] = [];
  for (let [i, j] = [0, 3]; i < j; i++) {
    reads.push(() => i);
  }
  for (let [i] = [0], k = 10; i < 2; i++, k++) {
    reads.push(() => k * 100 + i);
  }
  return reads.map((read) => String(read())).join();
}

// case-clause-early-write
function tally(kind: number): number {
  switch (kind) {
    case 1:
      let count = 1;
      return count;
    default:
      count = 5;
      return count;
  }
}
function tallied(kind: number): string {
  try {
    return String(tally(kind));
  } catch (error) {
    return error instanceof ReferenceError ? "ReferenceError" : "other";
  }
}

// type-query-order
const next = (): number => later + step(1);
const base: number = 5;
let later: typeof base = 7;
const step = (n: typeof base): number => n + 1;
function configured(): number {
  const defaults = { port: 1 };
  type Config = typeof defaults;
  const config: Config = { port: 2 };
  return config.port + defaults.port;
}

// instanceof-unrelated
class Cat {
  name: string = "cat";
}
class Dog {
  name: string = "dog";
}
class Box<T> {
  v: T;
  constructor(v: T) {
    this.v = v;
  }
}
class TextBox extends Box<string> {
  s: number = 1;
}
function unrelated(cat: Cat, box: Box<number>): string {
  if (cat instanceof Dog) {
    return "a dog";
  }
  if (box instanceof TextBox) {
    return "a text box";
  }
  return cat.name + box.v;
}

// duplicate-case
function labelled(s: string): string {
  switch (s) {
    case "a":
      return "first";
    case "a":
      return "second";
    default:
      return "none";
  }
}

// override-compat
class Base {
  value(): unknown {
    return 1;
  }
  sum(x: number, y?: number): number {
    return x + (y ?? 0);
  }
}
class Derived extends Base {
  value(): void {}
  sum(x: number, y: number | undefined, ...zs: number[]): number {
    return x * 10 + (y ?? 5) + zs.length * 100;
  }
}
function overridden(): string {
  const derived = new Derived();
  const viewed: Base = derived;
  return [viewed.value(), viewed.sum(1), viewed.sum(1, 2), derived.sum(1, 2, 3, 4)].map(String).join();
}

// generic-function-inference
type Identity = <T>(value: T) => T;
interface GenericIdentity extends Identity {}
const id = <U,>(x: U): U => x;
function apply<T>(f: (v: T) => T, v: T): T {
  return f(v);
}
function inferred(same: GenericIdentity): string {
  const n = apply(id, 4);
  return same("a") + same(2) + (n + 1);
}

// empty-body-result
const nothing: () => string | undefined = () => {};

// self-applied-utility
type Tree = { value: number; children: Partial<Tree>[] };
interface Linked {
  id: number;
  next: Readonly<Linked> | null;
}
function selfApplied(tree: Tree, list: Linked): string {
  const values = tree.children.map((child) => String(child.value));
  return values.join() + (list.next === null ? "" : list.next.id);
}

// narrowed-key-path
const key: string | null = "k";
function keyed(leaves: Record<string, Leaf>): number {
  if (key !== null && leaves[key] !== undefined && leaves[key].z !== null) {
    const n: number = leaves[key].z;
    return n;
  }
  return 0;
}
class Leaf {
  z: number | null = 3;
}

// compared-operand-write
function compared(box: { value: number | undefined }): number {
  if (box.value !== void (box.value = undefined)) {
    return box.value;
  }
  return 0;
}

// tuple-as-mutable-array
function add(xs: number[]): void {
  xs.push(3);
}
function added(): string {
  const pair: [number, number] = [1, 2];
  add(pair);
  return JSON.stringify(pair);
}

function main(): number {
  check(grammar(isNumber, 1), 5, 1);
  check(grammar(isNumber, "abc"), 6, 2);
  check(captured(), "0,1,2,1000,1101", 3);
  check(tallied(1), "1", 4);
  check(tallied(2), "ReferenceError", 5);
  check(next(), 9, 6);
  check(configured(), 3, 7);
  check(unrelated(new Cat(), new Box<number>(1)), "cat1", 8);
  check(labelled("a"), "first", 9);
  check(overridden(), "undefined,15,12,212", 10);
  check(inferred((value) => value), "a25", 11);
  check(nothing() ?? "none", "none", 12);
  check(
    selfApplied({ value: 1, children: [{ value: 2 }, {}] }, { id: 1, next: { id: 2, next: null } }),
    "2,undefined2",
    13,
  );
  check(keyed({ k: new Leaf() }), 3, 14);
  check(compared({ value: 1 }), undefined, 15);
  check(added(), "[1,2,3]", 16);
  return failed;
}
