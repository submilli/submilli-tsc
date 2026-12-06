// result: 0
// An accessor of a script's subclass named as the internal slot of the
// class the host makes the objects of (INT-071): the slot is no member of
// the class, so the accessor is the subclass's own, read and written by
// its name, and overridden below.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Read extends Map<string, number> {
  get "[[MapData]]"(): number {
    return this.size + 2;
  }
}
class Kept extends Set<string> {
  held = 0;
  get "[[SetData]]"(): number {
    return this.held;
  }
  set "[[SetData]]"(v: number) {
    this.held = v * 2;
  }
}
class Below extends Read {
  get "[[MapData]]"(): number {
    return super["[[MapData]]"] + 10;
  }
}
function main(): number {
  const read = new Read();
  read.set("a", 1);
  check(read["[[MapData]]"] === 3, 1);
  check(read.get("a") === 1 && read.size === 1, 2);
  const kept = new Kept();
  kept.add("x");
  kept["[[SetData]]"] = 4;
  check(kept["[[SetData]]"] === 8 && kept.has("x"), 3);
  const below = new Below();
  below.set("a", 1).set("b", 2);
  check(below["[[MapData]]"] === 14, 4);
  return failed;
}
