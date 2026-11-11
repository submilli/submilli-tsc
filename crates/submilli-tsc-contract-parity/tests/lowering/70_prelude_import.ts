// result: 0
// An import of a prelude namespace under its own name from a specifier
// that names nothing binds the global.
import { Math } from "std:math";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(Math.floor(1.5) === 1, 1);
  check(Math.max(1, 2) === 2, 2);
  return failed;
}
