// result: 0
// A `switch` the lowering runs in its form that runs on from clause to
// clause (INT-055, D-367, TypeScript's meaning) though no clause runs into
// the next (one that does is TypeScript's TS7029 in submilli mode, INT-008,
// `noFallthroughCasesInSwitch`): a `default` in the middle that shares a
// body with `case`s; a clause whose statements end in an `if` of two
// `return`s; `continue` and `break` from such a `switch` in a loop, from
// a clause that ends in an `if` of two jumps and from a `default` that
// shares a body with a `case`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function shared(n: number): string {
  let out = "";
  switch (n) {
    case 1:
      out += "x";
      break;
    case 2:
    default:
    case 3:
      out += "y";
  }
  return out;
}
function ends(n: number, b: boolean): string {
  let out = "";
  switch (n) {
    case 1:
      if (b) {
        return "early";
      } else {
        return "late";
      }
    case 2:
      out += "!";
  }
  return out;
}
function looped(): string {
  let out = "";
  for (let i = 0; i < 5; i++) {
    switch (i) {
      case 0:
        if (out === "") {
          out += "z";
          continue;
        } else {
          break;
        }
      case 1:
        out += "o";
        continue;
      default:
      case 3:
        out += ".";
        if (i === 4) {
          break;
        }
        out += i;
    }
    out += ";";
  }
  return out;
}
function main(): number {
  check(shared(1) === "x" && shared(2) === "y", 1);
  check(shared(3) === "y" && shared(7) === "y", 2);
  check(ends(1, true) === "early" && ends(1, false) === "late", 3);
  check(ends(2, true) === "!" && ends(3, true) === "", 4);
  check(looped() === "zo.2;.3;.;", 5);
  return failed;
}
