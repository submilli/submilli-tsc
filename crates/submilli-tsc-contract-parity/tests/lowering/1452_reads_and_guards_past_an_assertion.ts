// result: 0
// The prelude's `assert` asserts its condition (CD-147, PRF-134): what is read
// past it has the type its test tells, as past `if (!(…)) throw …`, and a
// condition that is false throws before the read. Of a local, a path, a
// member's kind, an element's key, a class's field, a `let` it gives a value
// on one way, a closure, a loop, two in a row and
// within a branch; of guards and assertions whose bodies assert, with a
// value of each side; and of a body that ends by `assert(false)`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function failure(run: () => unknown): string {
  try {
    return `gave ${String(run())}`;
  } catch (e) {
    return e instanceof Error ? e.message : "no error";
  }
}
function text(v: unknown): number {
  assert(typeof v === "string", "no text");
  return v.length;
}
interface Node2 {
  value: number | null;
  next?: Node2;
}
function chained(n: Node2): number {
  assert(n.next !== undefined && n.next.value !== null, "no next");
  return n.next.value + 1;
}
type Shape = { kind: "circle"; r: number } | { kind: "square"; side: number } | { kind: "none" };
function area(s: Shape): number {
  assert(s.kind !== "none", "no shape");
  if (s.kind === "circle") {
    return 3 * s.r * s.r;
  }
  return s.side * s.side;
}
function never(s: never): never {
  assert(false, `never ${JSON.stringify(s)}`);
}
function sides(s: Shape): number {
  switch (s.kind) {
    case "circle":
      return 0;
    case "square":
      return 4;
    case "none":
      return -1;
    default:
      return never(s);
  }
}
class Account {
  owner: string | null = null;
  constructor(readonly limit?: number) {}
  name(): string {
    assert(this.owner !== null);
    return this.owner.toUpperCase();
  }
  twice(): number {
    assert(!!this.limit);
    return this.limit * 2;
  }
}
function given(ok: boolean): number {
  let n: number;
  if (ok) {
    n = 1;
  } else {
    assert(false, "not given");
  }
  return n + 1;
}
function total(vs: (number | string)[]): number {
  let sum = 0;
  for (const v of vs) {
    if (v === "skip") continue;
    assert(typeof v === "number", `a ${typeof v}`);
    sum += v;
  }
  return sum;
}
function later(v: string | undefined): () => number {
  assert(v !== undefined, "no value");
  return () => v.length;
}
function lengths(v: string | number, w: () => number | null): number {
  assert(typeof v === "string", "no string");
  const n = w();
  assert(n !== null, "no number");
  return v.length + n;
}
function either(v: string | number[]): number {
  if (typeof v !== "string") {
    assert(Array.isArray(v) && v.length > 0, "empty");
    return v[0]!;
  }
  return v.length;
}
function isText(v: unknown): v is string {
  if (typeof v === "number") {
    return false;
  }
  assert(typeof v === "string", "neither");
  return true;
}
interface Named {
  name: string;
  size: number;
}
function isNamed(v: unknown): v is Named {
  if (typeof v !== "object" || v === null || !("name" in v) || !("size" in v)) {
    return false;
  }
  assert(typeof v.name === "string", "a name of no text");
  assert(typeof v.size === "number" || typeof v.size === "string", "a size of no number");
  return typeof v.size === "number";
}
function mustBe(v: unknown): asserts v is number {
  assert(typeof v === "number" && v > 0, "no count");
}
function must(ok: boolean, what: string): asserts ok {
  assert(ok, `must: ${what}`);
}
function tried(v: unknown): string {
  try {
    assert(typeof v === "string", "not a string");
    return v.toUpperCase();
  } catch (e) {
    return e instanceof Error ? e.message : "";
  } finally {
    check(true, 0);
  }
}
let asked = 0;
function ask(): string {
  asked++;
  return "asked";
}
function first(v: { n: number } | null): number {
  assert(!!v, ask());
  return v.n;
}
function main(): number {
  check(text("four") === 4, 1);
  check(failure(() => text(4)) === "no text", 2);
  check(chained({ value: null, next: { value: 0 } }) === 1, 3);
  check(failure(() => chained({ value: 1, next: { value: null } })) === "no next", 4);
  check(failure(() => chained({ value: 1 })) === "no next", 5);
  check(area({ kind: "circle", r: 2 }) === 12 && area({ kind: "square", side: 3 }) === 9, 6);
  check(failure(() => area({ kind: "none" })) === "no shape", 7);
  check(sides({ kind: "square", side: 1 }) === 4 && sides({ kind: "none" }) === -1, 8);
  const account = new Account(5);
  check(failure(() => account.name()) === "assertion failed", 9);
  account.owner = "ann";
  check(account.name() === "ANN" && account.twice() === 10, 10);
  check(failure(() => new Account(0).twice()) === "assertion failed", 11);
  check(failure(() => new Account().twice()) === "assertion failed", 12);
  check(given(true) === 2 && failure(() => given(false)) === "not given", 13);
  check(total([1, "skip", 2]) === 3 && failure(() => total([1, "x"])) === "a string", 14);
  check(later("abc")() === 3 && failure(() => later(undefined)) === "no value", 15);
  check(lengths("ab", () => 1) === 3, 16);
  check(failure(() => lengths(1, () => 1)) === "no string", 17);
  check(failure(() => lengths("ab", () => null)) === "no number", 27);
  check(either("abc") === 3 && either([7]) === 7 && failure(() => either([])) === "empty", 18);
  const values: unknown[] = ["a", 1, null];
  const kinds = values.map((v) => failure(() => (isText(v) ? `text ${v.length}` : "other")));
  check(kinds.join() === "gave text 1,gave other,neither", 19);
  const rows: unknown[] = [{ name: "n", size: 1 }, { name: "n", size: "1" }, { name: 1, size: 1 }, { name: "n" }];
  const named = rows.map((v) => failure(() => (isNamed(v) ? v.name + v.size : "other")));
  check(named.join() === "gave n1,gave other,a name of no text,gave other", 20);
  check(failure(() => isNamed({ name: "n", size: null })) === "a size of no number", 21);
  const count: unknown = values[1];
  mustBe(count);
  check(count + 1 === 2 && failure(() => mustBe(0)) === "no count", 22);
  const word: string | number = values.length > 2 ? "word" : 1;
  must(typeof word === "string", "a word");
  check(word.length === 4 && failure(() => must(1 > 2, "less")) === "must: less", 23);
  check(tried("a") === "A" && tried(1) === "not a string", 24);
  check(first({ n: 3 }) === 3 && asked === 1, 25);
  check(failure(() => first(null)) === "asked" && asked === 2, 26);
  return failed;
}
