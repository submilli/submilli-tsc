// result: 0
// console: first line second 17
import { appendText, exists, readText, remove, size, writeText } from "submilli:fs";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(!exists("note.txt"), 1);
  writeText("note.txt", "first line");
  check(exists("note.txt"), 2);
  check(readText("note.txt") === "first line", 3);
  appendText("note.txt", " second");
  const text = readText("note.txt");
  check(text === "first line second", 4);
  check(size("note.txt") === 17, 5);
  remove("note.txt");
  check(!exists("note.txt"), 6);
  console.log(text, text.length);
  return failed;
}
