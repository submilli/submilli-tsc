// result: 0
// console: file 11 utf-8
// Values of the standard library's interfaces: their properties and
// methods are dispatched through the declaring interface.
import { exists, peek, readText, stat, writeText, writer } from "submilli:fs";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  writeText("data.txt", "hello world");
  const info = stat("data.txt");
  check(info.kind === "file", 1);
  check(info.size === 11, 2);
  check(info.modifiedAt > 0, 3);
  const head = peek("data.txt");
  check(head.preview === "hello world", 4);
  check(head.size === 11, 5);
  const out = writer("log.txt");
  out.writeLine("one");
  out.writeLine("two");
  out.close();
  check(exists("log.txt"), 6);
  check(readText("log.txt") === "one\ntwo\n", 7);
  check(stat("log.txt").size === 8, 8);
  console.log(info.kind, info.size, head.encoding);
  return failed;
}
