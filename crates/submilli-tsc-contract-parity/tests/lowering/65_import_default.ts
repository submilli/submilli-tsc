// result: 0
// A default import of a package binds the package's namespace.
import uuid from "submilli:uuid";
import crypto from "submilli:crypto";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(uuid.validate(uuid.v4()), 1);
  check(!uuid.validate(""), 2);
  check(uuid.v7().length === 36, 3);
  return failed;
}
