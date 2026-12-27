// result: 0
import { Seen, find, isKnown, isLate, isNew, missing } from "@test/seen";

let failed = 0;
function check(got: string, expected: string, id: number): void {
  if (got !== expected) {
    console.log(id, got);
    failed = failed === 0 ? id : failed;
  }
}
function called(id: string): string {
  const known = isKnown(id);
  return [
    isNew(id) ? "new" : "old",
    isKnown(id) ? "known" : "none",
    isLate(id) ? "late" : "soon",
    String(isNew(id) || "or"),
    String(isNew(id) && 5),
    String(!isNew(id)),
    known ? "known" : "none",
  ].join(" ");
}
function held(id: string): string {
  const fresh = isNew(id);
  let late;
  late = isLate(id);
  const seen = new Seen();
  const has = seen.has(id);
  const again = seen.isNew(id);
  const words = [fresh ? "new" : "old", late ? "late" : "soon", has ? "has" : "not", again ? "again" : "once"];
  return words.concat(String(fresh || "or"), String(fresh && 5), String(!fresh)).join(" ");
}
// (The result of another module's function, of an object that is always truthy, is
// tested: I-984.)
function outcome(id: string): string {
  try {
    return find(id) ? "found" : "none";
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "other";
  }
}
function main(): number {
  check(called("z"), "new none late true 5 false none", 1);
  check(called("a"), "old known soon or false true known", 2);
  check(called(""), "old none soon or  true none", 3);
  check(held("z"), "new late has again true 5 false", 4);
  check(held("a"), "old soon not once or false true", 5);
  check(missing ? "missing" : "there", "missing", 6);
  check(outcome("a"), "found", 7);
  check(outcome("z"), "TypeError", 8);
  return failed;
}
