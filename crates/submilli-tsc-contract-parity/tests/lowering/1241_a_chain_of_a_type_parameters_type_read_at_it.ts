// result: 0
// Where a chain of a type parameter's type whose `?.` tests a read that may
// find no value is read at that type, and the read finds none, it throws the
// chain's `MissingValueError`, which names the read (row `missing-value`,
// INT-143), as a chain of any other type does (JavaScript would give
// `undefined`): a result, an argument, a template, a local a closure captures,
// a use of a local that holds it; of an instance that has `undefined` too.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function missing(f: () => unknown): string {
  try {
    f();
  } catch (e) {
    return e instanceof Error && e.name === "MissingValueError" ? e.message : "other";
  }
  return "none";
}
type V<T> = { v: T };
type N = number | undefined;
function show<T>(x: T): string {
  return String(x);
}
function result<T>(vs: V<T>[], i: number): T {
  return vs[i]?.v;
}
function constrained<T extends number>(vs: V<T>[], i: number): number {
  return vs[i]?.v + 1;
}
function argument<T>(vs: V<T>[], i: number): string {
  return show<T>(vs[i]?.v);
}
function template<T>(vs: V<T>[], i: number): string {
  return `${vs[i]?.v}`;
}
function captured<T>(vs: V<T>[], i: number): () => T {
  const h = vs[i]?.v;
  return () => h;
}
function held<T>(vs: V<T>[], i: number): T {
  const h = vs[i]?.v;
  return h;
}
function element<T>(vs: T[][], i: number): T {
  return vs[i]?.[0];
}
function key<T extends object, K extends keyof T>(vs: T[], i: number, k: K): T[K] {
  return vs[i]?.[k];
}
function main(): number {
  check(missing(() => result<number>([], 0)) === "`vs[i]` on line 29 found no value", "a result");
  check(missing(() => result<N>([], 0)) === "`vs[i]` on line 29 found no value", "a result of an instance with `undefined`");
  check(missing(() => constrained([], 0)) === "`vs[i]` on line 32 found no value", "an operand");
  check(missing(() => argument<number>([], 0)) === "`vs[i]` on line 35 found no value", "an argument");
  check(missing(() => template<N>([], 0)) === "`vs[i]` on line 38 found no value", "a template");
  check(missing(() => captured<number>([], 0)) === "`vs[i]` on line 41 found no value", "a captured local");
  check(missing(() => held<N>([], 0)) === "`h` is missing: `vs[i]` on line 45 found no value", "a held local's use");
  check(missing(() => element<number>([], 0)) === "`vs[i]` on line 49 found no value", "an element");
  check(missing(() => key<{ a: number }, "a">([], 0, "a")) === "`vs[i]` on line 52 found no value", "a key");
  check(missing(() => result<number>([{ v: 1 }], 0)) === "none" && result<N>([{ v: undefined }], 0) === undefined, "present");
  check(constrained([{ v: 1 }], 0) === 2 && held<N>([{ v: 1 }], 0) === 1 && captured<N>([{ v: undefined }], 0)() === undefined, "held, present");
  return failures;
}
