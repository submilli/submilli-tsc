// result: 0
// A clause that runs into the next is TypeScript's TS7029 in submilli mode
// (INT-008, `noFallthroughCasesInSwitch`); `// @ts-ignore` above each one
// suppresses it, so the program runs as JavaScript runs it.
// A `case` that runs into the next (INT-055, D-367, TypeScript's meaning):
// the clauses run on from the one that matches until a `break`, a
// `return` or the end; a `default` in the middle runs on into the clauses
// after it, and a `case` into the `default`; a `default` that shares a
// body with a `case`; a clause whose statements end in an `if` of two
// `return`s; a `switch` in a `switch`; `continue` and `break` from a
// clause that runs on, in a loop.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function chain(n: number): string {
  let out = "";
  switch (n) {
    // @ts-ignore
    case 1:
      out += "a";
    // @ts-ignore
    case 2:
      out += "b";
    case 3:
      out += "c";
      break;
    case 4:
      out += "d";
  }
  return out;
}
function middle(n: number): string {
  let out = "";
  switch (n) {
    // @ts-ignore
    case 1:
      out += "one";
    // @ts-ignore
    default:
      out += "-default";
    case 2:
      out += "-two";
      break;
    case 3:
      out += "three";
  }
  return out;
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
    // @ts-ignore
    case 1:
      if (b) {
        return "early";
      } else {
        out += "late";
      }
    case 2:
      out += "!";
  }
  return out;
}
function nested(a: number, b: number): string {
  let out = "";
  switch (a) {
    // @ts-ignore
    case 1:
      switch (b) {
        // @ts-ignore
        case 1:
          out += "11";
        case 2:
          out += "-2";
          break;
      }
    case 2:
      out += "|a2";
      break;
    default:
      out += "|other";
  }
  return out;
}
function looped(): string {
  let out = "";
  for (let i = 0; i < 5; i++) {
    switch (i) {
      // @ts-ignore
      case 0:
        out += "z";
      case 1:
        out += "o";
        continue;
      // @ts-ignore
      case 3:
        out += "t";
      default:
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
  check(chain(1) === "abc", 1);
  check(chain(2) === "bc", 2);
  check(chain(3) === "c", 3);
  check(chain(4) === "d", 4);
  check(chain(5) === "", 5);
  check(middle(1) === "one-default-two", 6);
  check(middle(9) === "-default-two", 7);
  check(middle(2) === "-two", 8);
  check(middle(3) === "three", 9);
  check(shared(1) === "x" && shared(2) === "y", 10);
  check(shared(3) === "y" && shared(7) === "y", 11);
  check(ends(1, true) === "early" && ends(1, false) === "late!", 12);
  check(ends(2, true) === "!" && ends(3, true) === "", 13);
  check(nested(1, 1) === "11-2|a2", 14);
  check(nested(1, 3) === "|a2", 15);
  check(nested(5, 1) === "|other", 16);
  check(looped() === "zoo.2;t.3;.;", 17);
  return failed;
}
