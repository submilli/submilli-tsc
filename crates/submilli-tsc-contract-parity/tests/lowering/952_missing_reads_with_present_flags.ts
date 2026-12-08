// result: 0
// Row `missing-value` (INT-010), upstream's front-end test
// `present_flag.ts` (SUB-2148) as a script: a local typed with a type
// parameter that holds a read that may find no value keeps a present
// flag. The flag follows the read it holds: a value that is no missing
// read is present even when it is `undefined`, a copy of another such
// local carries that local's state, and a null narrowing never proves the
// value present. (The chains through `?.` are INT-140's.)
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function fieldAssign<T>(xs: T[], o: { f: T }): T {
  let v = xs[0];
  v = o.f;
  return v;
}
function mixed<T>(xs: (T | string)[], ss: string[]): T | string {
  let v = xs[0];
  const s = ss[0];
  v = s;
  return v;
}
function assignExpr<T>(xs: T[], i: number): T {
  let v = xs[0];
  const w = (v = xs[i]);
  return v;
}
function notNull<T>(xs: T[], d: T): T {
  const v = xs[0];
  if (v !== null) {
    return v;
  }
  return d;
}
function isNull<T>(xs: (T | null)[], d: T): T {
  const v = xs[0];
  if (v === null) {
    return d;
  }
  return v;
}
function recordLocal<V>(r: Record<string, V>, k: string): V {
  const v = r[k];
  return v;
}
function stringIntoUnion<T>(xs: (T | string)[], s: string, i: number): T | string {
  let v = xs[0];
  v = s[i];
  return v;
}
function flaggedCopy<T>(xs: T[], i: number): T {
  const v = xs[i];
  let w = xs[0];
  w = v;
  return w;
}
function loopWritten<T>(xs: T[], n: number): T {
  let v = xs[0];
  const read = (): number => n;
  for (let i = 0; i < read(); i++) {
    v = xs[i];
  }
  return v;
}
function typeofAndTruthy<T>(xs: T[]): string {
  const v = xs[0];
  if (typeof v === "undefined") return "typeof";
  if (!v) return "falsy";
  return "present";
}
function nameOr(opts: { name?: string }, parts: string[]): string {
  let name: string | undefined = opts.name;
  if (name === undefined) name = parts[1];
  return name ?? "anon";
}
function findA(xs: string[]): string {
  let found: string | undefined;
  for (let i = 0; i < xs.length; i++) {
    if (xs[i].startsWith("a")) found = xs[i];
  }
  return `found: ${found}`;
}
function cleared(xs: number[]): string {
  let x: number | undefined = xs[0];
  x = undefined;
  return String(x);
}
function mergedPlain(xs: number[], c: boolean): string {
  let v: number | undefined;
  if (c) v = xs[3];
  return `${v}`;
}
function mergedGeneric<T>(xs: T[], c: boolean): string {
  let v: T | undefined;
  if (c) v = xs[3];
  return `${v}`;
}
function throws(f: () => void): string {
  try {
    f();
  } catch (e) {
    return e instanceof Error ? e.name : "not an error";
  }
  return "no throw";
}
function main(): number {
  check(fieldAssign<number | undefined>([], { f: undefined }) === undefined, "a field value is present");
  check(throws(() => mixed<number>([1], [])) === "MissingValueError", "a copy of a missing local");
  check(mixed<number>([1], ["s"]) === "s", "a copy of a present local");
  check(throws(() => assignExpr<number>([1], 5)) === "MissingValueError", "an assignment expression");
  check(assignExpr<number | undefined>([1, undefined], 1) === undefined, "an assignment expression of a present undefined");
  check(throws(() => notNull<number>([], 3)) === "MissingValueError", "!== null keeps the check");
  check(throws(() => isNull<number>([], 3)) === "MissingValueError", "=== null keeps the check");
  check(notNull<number | undefined>([undefined], 3) === undefined, "!== null of a present undefined");
  check(isNull<number>([null], 3) === 3, "=== null of a present null");
  const record: Record<string, number | undefined> = { k: undefined };
  check(recordLocal(record, "k") === undefined, "a record local holding a present undefined");
  check(throws(() => recordLocal(record, "zz")) === "MissingValueError", "a record local holding a missing key");
  check(stringIntoUnion<number>([1], "ab", 1) === "b", "a string read into a generic local");
  check(throws(() => stringIntoUnion<number>([1], "ab", 5)) === "MissingValueError", "a missing string read");
  check(flaggedCopy<number | undefined>([undefined], 0) === undefined, "a flagged copy of a present undefined");
  check(throws(() => flaggedCopy<number>([1], 3)) === "MissingValueError", "a flagged copy of a missing read");
  check(loopWritten<number | undefined>([1, undefined], 2) === undefined, "a loop-written local");
  check(throws(() => loopWritten<number>([1], 2)) === "MissingValueError", "a loop-written missing read");
  check(typeofAndTruthy<number>([]) === "typeof", "typeof on a missing read");
  check(typeofAndTruthy<number>([0]) === "falsy", "truthiness on a present value");
  check(nameOr({}, ["x", "y"]) === "y", "a fallback read");
  check(nameOr({}, []) === "anon", "a missing fallback read");
  check(findA(["b", "c"]) === "found: undefined", "a local never assigned");
  check(findA(["b", "ab"]) === "found: ab", "a local assigned in a loop");
  check(cleared([1]) === "undefined", "a local cleared to undefined");
  check(mergedPlain([1], true) === "undefined", "a merge without a flag");
  check(mergedPlain([1], false) === "undefined", "a merge without a flag, unassigned");
  check(mergedGeneric<number>([1], true) === "undefined", "a merge with a flag");
  check(mergedGeneric<number>([1], false) === "undefined", "a merge with a flag, unassigned");
  return failures;
}
