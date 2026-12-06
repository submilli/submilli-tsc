// result: 0
// A member of a script's subclass named as the internal slot of the class
// the host makes the objects of (INT-071; I-636, SUB-2657): JavaScript's
// slots are no properties, so the name is the subclass's own.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Counted extends Map<string, number> {
  "[[MapData]]" = 5;
}
class Told extends Map<string, number> {
  "[[MapData]]"(): number {
    return 3;
  }
}
class Read extends Map<string, number> {
  get "[[MapData]]"(): number {
    return this.size + 2;
  }
}
class Kept extends Set<string> {
  "[[SetData]]": string = "s";
}
class Matched extends RegExp {
  "[[RegExpMatcher]]" = 7;
}
function main(): number {
  const counted = new Counted();
  counted.set("a", 1);
  check(counted.size + counted["[[MapData]]"] === 6, 1);
  counted["[[MapData]]"] = 8;
  check(counted["[[MapData]]"] === 8 && counted.get("a") === 1, 2);
  const told = new Told();
  told.set("a", 1);
  check(told.size + told["[[MapData]]"]() === 4, 3);
  const read = new Read();
  read.set("a", 1);
  check(read["[[MapData]]"] === 3, 4);
  const kept = new Kept();
  kept.add("x");
  check(kept["[[SetData]]"] === "s" && kept.has("x"), 5);
  const matched = new Matched("a+");
  check(matched["[[RegExpMatcher]]"] === 7 && matched.test("caat"), 6);
  return failed;
}
