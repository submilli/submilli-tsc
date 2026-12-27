// result: 0
// An error the typed clauses of a nested `try` do not catch carries the
// writes before it to the outer clause, whose type of the variable says so
// (row `nested-try-rethrow-flow`, O-196, PRF-009).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Own extends Error { }
function raise(k: number): void {
  if (k === 0) throw new RangeError("r");
  if (k === 1) throw new Own("o");
  if (k === 2) throw new Error("e");
}
function f(k: number): string {
  let x: string | number = "a";
  try {
    try {
      x = k + 10;
      raise(k);
      x = "none";
    } catch (e: RangeError) {
      x = "range";
    } catch (e: Own) {
      x = "own";
    }
  } catch (e) {
    return typeof x === "number" ? "number " + x : "string " + x.length;
  }
  return x;
}
function kept(k: number): number {
  let x: string | number = "abc";
  try {
    try {
      raise(k);
    } catch (e: Own) {
      x = "own";
    }
  } catch (e) {
    return x.length;
  }
  return -1;
}
function main(): number {
  check(f(0) === "range", 1);
  check(f(1) === "own", 2);
  check(f(2) === "number 12", 3);
  check(f(3) === "none", 4);
  check(kept(2) === 3 && kept(1) === -1, 5);
  return failed;
}
