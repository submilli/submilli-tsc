// result: 0
// trusts its guards: a function's own type is no test's
// A callable of the global scope that a type guard narrowed (INT-054,
// I-269): an intrinsic (`JSON.parse`, a property of the intrinsics'
// object), a namespace's function by name and by a literal key, a
// function of the global scope and a package's function, each (a property
// held in a `const` first, row `stable-predicate-reference`, PRF-028) read in
// the guard's branch at the narrowed type (the guard's, or its
// intersection with the function's: the guard below only tests that the
// value is a function, which these are, and no read reads `tag`), the
// reference held and the held value narrowed: the same function, called
// at the narrowed type.
import { v4 } from "submilli:uuid";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function isParse(x: unknown): x is (text: string, extra?: number) => string {
  return typeof x === "function";
}
function isTagged(x: unknown): x is { tag: string } {
  return typeof x === "function";
}
function main(): number {
  const parse = JSON.parse;
  if (isParse(parse)) {
    const p = parse;
    check(String(p("12", 2)) === "12", 1);
  } else {
    check(false, 2);
  }
  const abs = Math.abs;
  if (isTagged(abs)) {
    const a = abs;
    check(a(-2) === 2, 3);
  }
  const byKey = Math["abs"];
  if (isTagged(byKey)) {
    const b = byKey;
    check(b(-5) === 5, 4);
  }
  if (isTagged(parseInt)) {
    const q = parseInt;
    check(q("12") === 12, 5);
  }
  if (isTagged(v4)) {
    const make = v4;
    check(make().length === 36, 6);
  }
  return failed;
}
