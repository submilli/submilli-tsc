// result: 0
// A condition's `&&` in a loop, inside a branch that no value of `x`
// reaches (INT-006): TypeScript's flow walk reads `x` there as its
// unfinished `never` the first time and types `!x` again for the
// condition's test. The tree has the types of the one check that typed the
// `&&`, and the module loads; the branch never runs.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function f(x: "a" | "b", u: unknown): string {
  let acc = "";
  if (x !== "a" && x !== "b") {
    let p: boolean | string = true;
    let i = 0;
    while (i < 1) {
      i = i + 1;
      if (typeof u === "number") {
        acc = acc.concat("n");
      }
      p = "";
      acc = acc.concat(String(p && !x ? u : "s"), ",");
    }
  }
  return acc.concat("R");
}
function g(x: "a" | "b", s: string): string {
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    if (x === "a") {
      acc = acc.concat("a");
    } else if (x === "b") {
      acc = acc.concat("b");
    } else {
      if (s && !x) {
        acc = acc.concat("?");
      }
    }
  }
  return acc;
}
function main(): number {
  check(f("a", 1) === "R", 1);
  check(f("b", "u") === "R", 2);
  check(g("a", "s") === "aa", 3);
  check(g("b", "") === "bb", 4);
  return failed;
}
