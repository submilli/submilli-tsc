// result: 0
// Row `missing-value` (INT-010), the reads of upstream's front-end test
// `constraint_chains.ts` (SUB-2148) that no `?.` holds (those are
// INT-140's): a read through a type parameter's constraint is decided as
// the constraint's read is.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
interface Named {
  name: string;
}
function bareName<T extends Named>(xs: T[]): string {
  return xs[0].name;
}
function lookup<R extends Record<string, number>>(r: R, k: string): number {
  return r[k] ?? -1;
}
function dotted<R extends Record<string, number>>(r: R): number {
  return r.foo ?? -1;
}
function throwsMissing(f: () => void): boolean {
  try {
    f();
  } catch (e) {
    return e instanceof Error && e.name === "MissingValueError";
  }
  return false;
}
function main(): number {
  check(throwsMissing(() => bareName([])), "a read through a constraint throws");
  check(lookup({ a: 1 }, "b") === -1 && lookup({ a: 1 }, "a") === 1, "a record read through a constraint");
  check(dotted({}) === -1 && dotted({ foo: 2 }) === 2, "a dotted read through a constraint");
  return failures;
}
