// result: 0
// console: a%20b%2Fc
import * as url from "submilli:url";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  const encoded = url.encodeComponent("a b/c");
  check(encoded === "a%20b%2Fc", 1);
  check(url.decodeComponent(encoded) === "a b/c", 2);
  check(url.decodeComponent("plain") === "plain", 3);
  console.log(encoded);
  return failed;
}
