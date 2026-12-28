// result: 0
// A checked cast whose type holds an intersection with a class (D-1201) and
// one with a generic mapped type (D-1182): the class is tested by its
// `instanceof`, inside the members that TypeScript knows too; one that a cast
// tests only in part, at a type argument, by its members. Each check prints
// its number where it fails. (A cast is checked, O-40, and a narrowed field,
// O-163: JavaScript throws in none of checks 2, 4, 6, 9 and 12.)

let failed = 0;
function check(holds: boolean, id: number): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}
function throws(run: () => void): boolean {
  try {
    run();
    return false;
  } catch (e) {
    return e instanceof TypeError;
  }
}

class Shape {
  constructor(public v: number = 1) {}
  m(): number { return this.v; }
}
enum Level { Low = 1, High = 2 }
type Coded = Shape & { code: number };
type Known<T> = Partial<T> & { x: number };
type Both<T> = { known: Known<T>; coded: Coded };
type Inside<T> = Partial<T> & { x: Coded; level?: Level; next?: Inside<T> };
type Beside<T> = Partial<T> & Shape & { code: number };
interface Any { a?: 1 }

function both<T extends object>(u: unknown): string {
  const p = u as Both<T>;
  return `${p.known.x}${p.coded.m()}${p.coded.code}`;
}
function inside<T extends object>(u: unknown): string {
  const p = u as Inside<T>;
  return `${p.x.m()}${p.level}${p.next ? p.next.x.m() : "-"}`;
}
function beside<T extends object>(u: unknown): string {
  const p = u as Beside<T>;
  return `${p.m()}${p.code}`;
}
function either<T extends object>(u: unknown): string {
  const p = u as Known<T> | Coded;
  return "code" in p ? `code${p.code}` : `x${p.x}`;
}
function listed<T extends object>(u: unknown): string {
  const p = u as [Known<T>, Coded][];
  return p.map(([known, coded]) => `${known.x}${coded.m()}`).join();
}
function parsed<T extends object>(text: string): number {
  const p: Partial<T> & { x: number; coded?: Coded } = JSON.parse(text);
  return p.x;
}

class Holder {
  held: unknown = null;
  put(value: unknown): void { this.held = value; }
}
class Narrow<T extends object> extends Holder {
  override held: Partial<T> & { x: Coded } = { x: coded(1) } as Partial<T> & { x: Coded };
  read(): number { return this.held.x.code; }
}

class Box<V> {
  w: Partial<V> & { x: number };
  constructor(w: Partial<V> & { x: number }) { this.w = w; }
}
class Tagged<V> { k = 1; }
function boxed<T extends object>(u: unknown): string {
  const p = u as { at: Box<T> & { n: number } };
  return `${p.at.w.x}${p.at.n}`;
}
function tagged(u: unknown): string {
  const p = u as Tagged<number> & { n: number };
  return `${p.k}${p.n}`;
}
function tags<T extends object>(text: string): number {
  const p: Partial<T> & { x: number; tag?: Tagged<T> & { n: number } } = JSON.parse(text);
  return p.x;
}

// An array beside a mapped type, by a number key in a pattern.
function elements<T>(x: Partial<T> & string[], i: number): string {
  const { [i]: v, length } = x;
  let w: string;
  ({ [i]: w } = x);
  return `${v}${w}${length}`;
}

function coded(v: number): Coded { return Object.assign(new Shape(v), { code: 3 }); }
const plain = { v: 1, code: 3, m(): number { return 0; } };

function main(): number {
  check(both<Any>({ known: { x: 1 }, coded: coded(2) }) === "123", 1);
  check(throws(() => both<Any>({ known: { x: 1 }, coded: plain })) && throws(() => both<Any>({ known: { x: "1" }, coded: coded(2) })), 2);
  check(inside<Any>({ x: coded(2), level: Level.High, next: { x: coded(4) } }) === "224", 3);
  check(throws(() => inside<Any>({ x: plain })) && throws(() => inside<Any>({ x: coded(2), level: 7 })), 4);
  check(beside<Any>(coded(5)) === "53", 5);
  check(throws(() => beside<Any>(plain)), 6);
  check(either<Any>(coded(2)) === "code3" && either<Any>({ x: 6 }) === "x6", 7);
  check(listed<Any>([[{ x: 1 }, coded(2)], [{ x: 3 }, coded(4)]]) === "12,34", 8);
  check(throws(() => listed<Any>([[{ x: 1 }, plain]])), 9);
  check(parsed<Any>('{"x":7}') === 7, 10);
  const narrow = new Narrow<Any>();
  narrow.put({ x: coded(2) });
  check(narrow.read() === 3, 11);
  narrow.put({ x: plain });
  check(throws(() => narrow.read()), 12);
  check(boxed<Any>({ at: Object.assign(new Box<Any>({ x: 4 }), { n: 3 }) }) === "43", 13);
  check(tagged(Object.assign(new Tagged<number>(), { n: 5 })) === "15", 14);
  check(tags<Any>('{"x":8}') === 8, 15);
  check(elements<Any>(["p", "q"] as Partial<Any> & string[], 1) === "qq2", 16);
  return failed;
}
