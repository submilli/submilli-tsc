// result: 0
// console: 5 file
// Members through a bound that is an interface of the standard library:
// a property an object of its shape holds (also read with an optional
// chain), and a method.
import { stat, writeText, writer } from "submilli:fs";
import type { FileWriter, Stat } from "submilli:fs";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function bytes<T extends Stat>(of: T): number {
  return of.size;
}
function kind<T extends Stat>(of: T): string {
  return of.kind;
}
function chained<T extends Stat>(of: T): number {
  return of?.size;
}
function line<T extends FileWriter>(to: T, text: string): T {
  to.writeLine(text);
  return to;
}
function main(): number {
  writeText("five.txt", "12345");
  const info = stat("five.txt");
  check(bytes(info) === 5, 1);
  check(kind(info) === "file", 2);
  check(chained(info) === 5, 4);
  const out = line(line(writer("lines.txt"), "a"), "b");
  out.close();
  check(stat("lines.txt").size === 4, 3);
  console.log(bytes(info), kind(info));
  return failed;
}
