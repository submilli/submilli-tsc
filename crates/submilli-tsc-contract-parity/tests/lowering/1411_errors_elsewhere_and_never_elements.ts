// result: 0
// A use inferred from a local that holds a stored read, beside a function whose
// inferred result is an error in another at the read's `undefined` (I-1675); an
// element of a missing local that TypeScript narrows to `never` (I-920); and a
// member of an operator over a value TypeScript rules out and a class's instance
// (I-1677): each as JavaScript (INT-262).
let failures = 0;
function check(got: unknown, expected: string, what: string): void {
  if (String(got) !== expected) {
    console.log(what, String(got));
    failures++;
  }
}
let G: number | undefined = 1;
let H: number | undefined = 1;
const none: number[] = [];
const some = [7];
function id<T>(x: T): T {
  return x;
}

// The error is in `usesResult`, which holds no read.
function result() {
  G = some[0];
  const v = G;
  return id(v);
}
function usesResult(): number {
  return result() + 1;
}
class Holder {
  p;
  constructor() {
    G = some[0];
    const v = G;
    this.p = id(v);
  }
  m() {
    G = some[0];
    const v = G;
    return { a: id(v) };
  }
}
function usesHolder(): number {
  return new Holder().p + new Holder().m().a;
}
const arrow = () => {
  G = some[0];
  const v = G;
  return id(v);
};
const made = () => arrow();
function usesArrow(): number {
  return made() + 1;
}
// Another result, which its caller tests.
function tested() {
  G = none[5];
  const v = G;
  return id(v);
}
function usesTested(): number {
  return tested() ?? 4;
}
// One read of two.
function both(): number {
  G = none[5];
  H = some[0];
  const v = G;
  const w = H;
  return (id(v) ?? 2) * 10 + id(w) + 1;
}
function nested(): number {
  G = none[5];
  const v = G;
  const inner = () => {
    H = some[0];
    const w = H;
    return id(w);
  };
  return (id(v) ?? 3) * 10 + inner() + 1;
}
// Many reads that give an error beside one that gives none, which comes last.
function manyInOne(): number {
  let sum = 0;
  G = some[0];
  const v0 = G;
  G = 1;
  const v1 = G;
  G = 2;
  const v2 = G;
  G = some[0];
  const v3 = G;
  G = some[0];
  const v4 = G;
  G = some[0];
  const v5 = G;
  sum += id(v0) - id(v3) + id(v4) - id(v5) + v1 + v2;
  return sum + (last() ?? 14);
}
function last() {
  G = none[5];
  const v = G;
  return id(v);
}
function local(): number {
  G = none[5];
  const v = G;
  return id(v) ?? 2;
}
function array(): number {
  G = none[5];
  const a = [];
  a.push(G);
  return a[0] ?? 5;
}

type Counts = Record<string, number>;
function element(rows: Counts[], k: string): string {
  const v = rows[5];
  if (v === undefined) {
    const held = v?.["n"];
    const same = v;
    return [
      v?.["n"] ?? 6,
      v?.[k] ?? 7,
      String(v?.["n"]),
      v?.["n"] === undefined,
      v?.["n"] ? 1 : 2,
      `${v?.["n"]}`,
      v?.["n"]?.["m"] ?? 8,
      v?.["n"] || 9,
      held ?? 10,
      same ?? 11,
    ]
      .map((x) => String(x))
      .join();
  }
  return String(v["n"] ?? "no n");
}
function row(rows: number[][]): number {
  const v = rows[5];
  if (v !== undefined) {
    return v[0] ?? 1;
  }
  return v?.[0] ?? 6;
}
// The key does not run past the missing value.
let keys = 0;
function key(): number {
  keys++;
  return 0;
}
function keyed(rows: number[][]): number {
  const v = rows[5];
  if (v === undefined) {
    return v?.[key()] ?? 6;
  }
  return 0;
}

type User = { id: string };
class C {
  a: number = 3;
  x = 1;
  get g(): number {
    return this.x;
  }
  set g(v: number) {
    this.x = v;
  }
}
class D extends C {
  b = 4;
}
function member(users: Record<string, User>, c: C): number {
  return (!users["z"] || c).a;
}
function left(users: Record<string, User>, c: C, p: boolean): number {
  return ((!users["z"] && p) || c).a;
}
// A right operand that may be missing is followed to the `?.`.
let K: C | undefined;
function missingRight(
  users: Record<string, User>,
  cs: C[],
  at: number,
): string {
  K = cs[at];
  const l: C | undefined = !users["z"] || cs[at];
  return [
    (!users["z"] || cs[at])?.a ?? 6,
    (!users["z"] || K)?.a ?? 6,
    l?.a ?? 6,
    (!users["z"] || cs[at]) ? 1 : 2,
  ].join();
}
function writes(users: Record<string, User>, c: C, d: D): string {
  (!users["z"] || c).a = 7;
  (!users["z"] || c).a++;
  (!users["z"] || c).a += 2;
  (!users["z"] || c).g = 9;
  return [
    c.a,
    (!users["z"] || c).g,
    (!users["z"] || d).b,
    (!users["z"] || d).x,
  ].join();
}

function main(): number {
  check(local(), "2", "local");
  check(array(), "5", "array");
  check(usesResult(), "8", "result");
  check(usesHolder(), "14", "holder");
  check(usesArrow(), "8", "arrow");
  check(usesTested(), "4", "tested");
  check(both(), "28", "both");
  check(nested(), "38", "nested");
  check(
    element([], "k"),
    "6,7,undefined,true,2,undefined,8,9,10,11",
    "element",
  );
  const five: Counts[] = [{}, {}, {}, {}, {}, { n: 5 }];
  check(element(five, "k"), "5", "an element there");
  check(row([]), "6", "row");
  check(row([[], [], [], [], [], [8]]), "8", "a row there");
  check(keyed([]), "6", "keyed");
  check(keys, "0", "keys");
  const users: Record<string, User> = { z: { id: "q" } };
  check(member(users, new C()), "3", "member");
  check(left(users, new C(), true), "3", "left");
  check(left({}, new C(), false), "3", "left, missing");
  check(missingRight(users, [new C()], 0), "3,3,3,1", "missing right, there");
  check(missingRight(users, [new C()], 5), "6,6,6,2", "missing right");
  check(manyInOne(), "17", "many in one function");
  check(writes(users, new C(), new D()), "10,9,4,1", "writes");
  return failures;
}
main();
