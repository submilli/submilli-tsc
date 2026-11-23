// result: 0
// `switch` (INT-055, D-367): each kind of literal label (a string, a
// number, a sign and a number, `true`, `false`, `null`, `undefined`, a
// member of a numeric and of a string enum, a template), labels that
// share a body, a `default` first, in the middle and last, an expression
// label compared with `===` in order and only until one matches, the
// discriminant evaluated once, `NaN` matching nothing and `-0` matching
// `0`, an empty `switch`, a top-level `switch`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum Color {
  Red,
  Green = 5,
}
enum Name {
  A = "a",
  B = "b",
}
let topLevel = "";
const topKey: string = "y";
switch (topKey) {
  case "x":
    topLevel = "x";
    break;
  case "y":
    topLevel = "y";
    break;
}
function ofNumber(n: number): string {
  switch (n) {
    case 0:
      return "zero";
    case -1:
      return "minus one";
    case 1:
    case 2:
      return "small";
    case 1.5:
      return "half";
    default:
      return "other";
  }
}
function ofString(s: string): number {
  switch (s) {
    default:
      return 0;
    case "a":
      return 1;
    case `b`:
      return 2;
    case "":
      return 3;
  }
}
function ofBoolean(b: boolean | null | undefined): string {
  switch (b) {
    case true:
      return "t";
    case false:
      return "f";
    case null:
      return "null";
    case undefined:
      return "undefined";
  }
}
function ofColor(c: Color): number {
  switch (c) {
    case Color.Red:
      return 10;
    case Color.Green:
      return 20;
  }
}
function ofName(n: Name): string {
  let out = "";
  switch (n) {
    case Name.A:
      out = "is a";
      break;
    default:
      out = "not a";
  }
  return out;
}
function mixed(v: string | number): string {
  switch (v) {
    case 1:
      return "one";
    case "1":
      return "string one";
    default:
      return typeof v;
  }
}
let reads = 0;
function key(): number {
  reads++;
  return 2;
}
let labels = "";
function label(text: string, value: number): number {
  labels += text;
  return value;
}
const two = 2;
function main(): number {
  check(topLevel === "y", 1);
  check(ofNumber(0) === "zero", 2);
  check(ofNumber(-1) === "minus one", 3);
  check(ofNumber(1) === "small" && ofNumber(2) === "small", 4);
  check(ofNumber(1.5) === "half", 5);
  check(ofNumber(7) === "other", 6);
  check(ofNumber(-0) === "zero", 7);
  check(ofNumber(NaN) === "other", 8);
  check(ofString("a") === 1 && ofString("b") === 2 && ofString("") === 3, 9);
  check(ofString("z") === 0, 10);
  check(ofBoolean(true) === "t" && ofBoolean(false) === "f", 11);
  check(ofBoolean(null) === "null" && ofBoolean(undefined) === "undefined", 12);
  check(ofColor(Color.Red) === 10 && ofColor(Color.Green) === 20, 13);
  check(ofName(Name.A) === "is a" && ofName(Name.B) === "not a", 14);
  check(mixed(1) === "one" && mixed("1") === "string one", 15);
  check(mixed(2) === "number" && mixed("x") === "string", 16);
  let t = 0;
  switch (key()) {
    case 1:
      t = 1;
      break;
    case two:
      t = 2;
      break;
    case 3:
      t = 3;
  }
  check(t === 2 && reads === 1, 17);
  let u = 0;
  switch (5) {
    case label("a", 1):
      u = 1;
      break;
    case label("b", 5):
      u = 5;
      break;
    case label("c", 5):
      u = 6;
      break;
    default:
      u = -1;
  }
  check(u === 5 && labels === "ab", 18);
  labels = "";
  switch (9) {
    case label("a", 1):
      u = 1;
      break;
    default:
      u = 0;
      break;
    case label("b", 2):
      u = 2;
  }
  check(u === 0 && labels === "ab", 19);
  switch (u) {
  }
  let none = 0;
  switch (t) {
    case 100:
      none = 1;
  }
  check(none === 0, 20);
  let nan = 0;
  switch (NaN) {
    case NaN:
      nan = 1;
      break;
    default:
      nan = 2;
  }
  check(nan === 2, 21);
  return failed;
}
