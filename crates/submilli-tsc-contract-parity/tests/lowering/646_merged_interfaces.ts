// result: 0
// Repeated interfaces merge (INT-025, O-73): one declaration of every
// part's members and bases, in the source's order; read, called,
// implemented by a class and an object literal, narrowed by a tag, at
// a generic part and in a function's block.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Named {
  name: string;
}
interface Counter extends Named {
  count(): number;
}
function use(c: Counter): string {
  return c.name + String(c.count()) + c.label();
}
interface Counter {
  label(): string;
}
class K implements Counter {
  name = "k";
  n = 2;
  count(): number {
    return this.n;
  }
  label(): string {
    return "!";
  }
}
interface Circle {
  kind: "circle";
}
interface Square {
  kind: "square";
  side: number;
}
interface Circle {
  r: number;
}
function area(s: Circle | Square): number {
  return s.kind === "circle" ? s.r * 3 : s.side * s.side;
}
interface Cell<T> {
  get(): T;
}
interface Cell<T> {
  set(v: T): void;
}
class NumberCell implements Cell<number> {
  v = 0;
  get(): number {
    return this.v;
  }
  set(v: number): void {
    this.v = v;
  }
}
function boxed<T>(v: T): number {
  interface Box {
    a: T;
  }
  interface Box {
    b: T[];
  }
  const box: Box = { a: v, b: [v, v] };
  return box.b.length;
}
interface Pair<T = number> {
  first: T;
}
interface Pair<T, U = string> {
  second: U;
}
interface Bounded<T> {
  get(): T;
}
interface Bounded<T extends { n: number }> {
  inc(t: T): number;
}
interface Opt {
  a: number;
}
interface Opt {
  a: number;
  b?: string;
}
function main(): number {
  check(use(new K()) === "k2!", 1);
  check(use({ name: "o", count: (): number => 5, label: (): string => "?" }) === "o5?", 2);
  check(area({ kind: "circle", r: 2 }) + area({ kind: "square", side: 3 }) === 15, 3);
  const cell: Cell<number> = new NumberCell();
  cell.set(4);
  check(cell.get() === 4, 4);
  check(boxed("x") === 2, 5);
  const o: Opt = { a: 1 };
  check(o.a === 1 && o.b === undefined, 6);
  const pair: Pair = { first: 2, second: "ab" };
  const other: Pair<boolean, number> = { first: true, second: 3 };
  check(pair.first + pair.second.length === 4 && other.first && other.second === 3, 7);
  const bounded: Bounded<{ n: number }> = { get: () => ({ n: 1 }), inc: (t) => t.n + 1 };
  check(bounded.inc(bounded.get()) === 2, 8);
  return failed;
}
