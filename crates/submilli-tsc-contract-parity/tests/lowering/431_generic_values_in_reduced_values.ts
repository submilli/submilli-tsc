// result: 0
// A generic function value inside a value TypeScript reduced to a plain
// function type (INT-038, D-323): a conditional's branch, `??`'s operand,
// an array literal's element, an object literal's property and an
// inferred result, of a generic `load` beside a plain `loadNum` it is a
// subtype of. Each is instantiated at the plain type (`T = number`), so
// the session's test of `T` passes the stored number; a local read
// before its declaration by a closure and a function of the block. The
// session's `get<T>` tests what it reads at `T`: the type argument
// reaches the body.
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
function loadNum(key: string): number | undefined {
  return -100;
}
function pick(c: boolean) {
  if (c) {
    return load;
  }
  return loadNum;
}
function main(): number {
  set("n", 5);
  const c = failed === 0;
  const branch = c ? load : loadNum;
  check(branch("n") === 5, 1);
  const typed: (key: string) => number | undefined = c ? load : loadNum;
  check(typed("n") === 5, 2);
  const none = c ? undefined : loadNum;
  const either = none ?? load;
  check(either("n") === 5, 3);
  const fs = [load, loadNum];
  check(fs[0]("n") === 5, 4);
  const o = { g: c ? load : loadNum };
  check(o.g("n") === 5, 5);
  check(pick(true)("n") === 5, 6);
  const later = (key: string): number | undefined => read(key);
  const read = <T>(key: string): T | undefined => get<T>(key);
  check(later("n") === 5, 7);
  function viaBlock(key: string): number | undefined {
    return read(key);
  }
  check(viaBlock("n") === 5, 8);
  return failed;
}
