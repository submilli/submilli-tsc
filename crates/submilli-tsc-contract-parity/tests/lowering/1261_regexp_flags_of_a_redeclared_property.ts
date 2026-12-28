// result: 0
// `flags` of a `RegExp` reads the instance's `global`, `ignoreCase` and the
// others (ECMA-262's `get RegExp.prototype.flags`), so a subclass's own are
// in it, and `toString` reads its `source` (I-630, SUB-2651).
class Quiet extends RegExp {
  override get global(): boolean {
    return false;
  }
}
class Loud extends RegExp {
  ignoreCase = true;
}
class Renamed extends RegExp {
  source = "x";
}

let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}

function main(): number {
  check(new Quiet("a", "g").flags === "", 1);
  check(new Loud("a", "g").flags === "gi", 2);
  check(new RegExp("a", "g").flags === "g", 3);
  check(new Renamed("a").toString() === "/x/", 4);
  return failed;
}
