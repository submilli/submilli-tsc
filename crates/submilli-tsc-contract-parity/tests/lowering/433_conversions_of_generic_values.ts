// result: 0
// The conversions of generic function values INT-048 lowers exactly, each
// at TypeScript's own type arguments: a conditional callee whose generic
// branch is instantiated at the call's (TypeScript's union signature), an
// assignment whose value is read (the target holds the instance, the
// value is the generic function), a generic value at an interface of one
// call signature, at a union of function types (the member TypeScript
// relates it to) and in a cast. The session's `get<T>` tests what it
// reads at `T`: the type argument reaches the body.
import { get, set } from "submilli:session";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
function count(key: string): number {
  return key.length;
}
interface NumLoader {
  (key: string): number | undefined;
}
function main(): number {
  set("n", 5);
  set("s", "text");
  const flag = failed === 0;
  // The conditional callee: `T = number`, from the result's context.
  const n: number | undefined = (flag ? load : count)<number>("n");
  check(n === 5, 1);
  const other = (flag ? count : load)<number>("abc");
  check(other === 3, 2);
  let held: (key: string) => number | undefined = (key) => -1;
  const g = (held = load);
  check(held("n") === 5, 3);
  check(g<string>("s") === "text", 4);
  const box: { f: (key: string) => string | undefined } = { f: (key) => undefined };
  const h = (box.f = load);
  check(box.f("s") === "text", 5);
  check(h<number>("n") === 5, 6);
  const i: NumLoader = load;
  check(i("n") === 5, 7);
  const u: ((key: string) => boolean) | ((key: string) => number | undefined) = load;
  check(u("n") === 5, 8);
  const c = load as (key: string) => string | undefined;
  check(c("s") === "text", 9);
  check((load as (key: string) => number | undefined)("n") === 5, 10);
  return failed;
}
