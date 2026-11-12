// result: 0
// Interfaces of the global scope with their type arguments: an iterator,
// a map and its read-only view, their methods and properties, and a
// value of each through a generic function.
import { decodeQuery } from "submilli:url";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function walk(it: Iterator<[number, string]>): string {
  return JSON.stringify(it.next());
}
function main(): number {
  const parts = "a,b".split(",");
  const it: Iterator<[number, string]> = parts.entries();
  check(walk(it).includes("\"a\""), 1);
  check(walk(id(it)).includes("\"b\""), 2);
  const query: Map<string, string> = decodeQuery("a=1&b=2");
  check(query.size === 2, 3);
  check(String(query.get("a")) === "1", 4);
  check(String(id(query).get("b")) === "2", 5);
  check(String(query.get("z")) === "undefined", 6);
  check(query.has("a"), 7);
  const view: ReadonlyMap<string, string> = query;
  check(view.size === 2, 8);
  check(String(view.get("b")) === "2", 9);
  check(query.set("c", "3").size === 3, 10);
  check(view.has("c"), 11);
  return failed;
}
