// result: 0
// A catch variable and the reads after a `try` as the checker types them
// (INT-056): the variable `unknown` (`useUnknownInCatchVariables`, under
// `strict`) and annotated `unknown`, narrowed by `typeof` and by `===`,
// passed on as `unknown`; a variable assigned in the `try` or in its
// clause, definitely assigned after it; one narrowed in the `try`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function describe(u: unknown): string {
  return typeof u;
}
function tagOf(x: Error): string {
  let r = "";
  try {
    throw x;
  } catch (e: unknown) {
    if (typeof e === "object") {
      r += "o";
    }
    if (typeof e === "string") {
      r += e.length;
    }
    if (e === x) {
      r += describe(e);
    }
  }
  return r;
}
function assigned(fail: boolean): number {
  let x: number;
  try {
    if (fail) {
      throw new Error("f");
    }
    x = 1;
  } catch {
    x = 2;
  }
  return x;
}
function narrowed(v: string | number): number {
  let n: string | number = v;
  try {
    n = 5;
    return n + 1;
  } finally {
    n = "s";
  }
}
function main(): number {
  check(tagOf(new Error("m")) === "oobject", 1);
  check(assigned(false) === 1 && assigned(true) === 2, 2);
  check(narrowed("a") === 6, 3);
  return failed;
}
