// result: 0
// Assertion signatures (CD-012, INT-036): `asserts x is T` and `asserts
// x` of a function, of a generic one, of a closure held at its type and
// of an interface's methods, own and inherited, with a guard among them.
// The reads after a call are narrowed by the checker.
interface Checker {
  isText(x: unknown): x is string;
  must(x: unknown): asserts x is string;
  sure(x: unknown): asserts x;
}
interface Strict extends Checker {
  level: number;
}
function assertNum(x: number | string): asserts x is number {
  if (typeof x !== "number") { throw new Error("not a number"); }
}
function ok(x: unknown): asserts x {
  if (!x) { throw new Error("falsy"); }
}
function present<T>(x: T | undefined): asserts x is T {
  if (x === undefined) { throw new Error("absent"); }
}
function pick(i: number): number | string {
  return i > 0 ? i : "none";
}
function maybe(i: number): number | undefined {
  return i > 0 ? i : undefined;
}
function main(): number {
  const v = pick(2);
  assertNum(v);
  if (v + 1 !== 3) { return 1; }
  const w = maybe(3);
  ok(w);
  if (w + 1 !== 4) { return 2; }
  const p = maybe(5);
  present(p);
  if (p !== 5) { return 3; }
  const check = (x: unknown): asserts x is string => {
    if (typeof x !== "string") { throw new Error("no text"); }
  };
  const held: (x: unknown) => asserts x is string = check;
  const z: unknown = "abc";
  held(z);
  if (z.length !== 3) { return 4; }
  const c: Checker = {
    isText: (x: unknown): x is string => typeof x === "string",
    must: (x: unknown): asserts x is string => {
      if (typeof x !== "string") { throw new Error("no text"); }
    },
    sure: (x: unknown): asserts x => {
      if (!x) { throw new Error("falsy"); }
    },
  };
  const a: unknown = "ab";
  if (!c.isText(a)) { return 5; }
  if (a.length !== 2) { return 6; }
  const b: unknown = "abc";
  c.must(b);
  if (b.length !== 3) { return 7; }
  const n = maybe(4);
  c.sure(n);
  if (n + 1 !== 5) { return 8; }
  // An interface inherits a base's guard and assertion signatures.
  const strict: Strict = {
    isText: (x: unknown): x is string => typeof x === "string",
    must: (x: unknown): asserts x is string => {
      if (typeof x !== "string") { throw new Error("no text"); }
    },
    sure: (x: unknown): asserts x => {
      if (!x) { throw new Error("falsy"); }
    },
    level: 2,
  };
  const d: unknown = "abcd";
  strict.must(d);
  if (d.length !== 4 + strict.level - 2) { return 9; }
  const e: unknown = 5;
  if (strict.isText(e)) { return 10; }
  return 0;
}
