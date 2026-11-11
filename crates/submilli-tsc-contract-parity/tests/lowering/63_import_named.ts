// result: 0
// console: 36 true false
import { v4, validate } from "submilli:uuid";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  const id = v4();
  check(id.length === 36, 1);
  check(validate(id), 2);
  check(!validate("not a uuid"), 3);
  check(id.charAt(8) === "-", 4);
  check(v4() !== id, 5);
  console.log(id.length, validate(id), validate("x"));
  return failed;
}
