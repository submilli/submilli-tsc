// result: 0
// A member of the global scope named through parentheses and after the
// operands of commas (INT-054, I-041): `(Math).floor(x)`, `(g(),
// Math).PI`, `(g(), (h(), Math))["abs"](x)`, `(g(), Temporal).Now`, an
// intrinsic, a static method and a namespace's function read as values,
// each operand evaluated once, in order, before the member's read and the
// call's arguments.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let order = "";
function g(): number {
  order = order + "g";
  return 1;
}
function h(): number {
  order = order + "h";
  return 2;
}
function arg(x: number): number {
  order = order + "a";
  return x;
}
function main(): number {
  check((Math).floor(2.5) === 2, 1);
  check((g(), Math).PI > 3 && order === "g", 2);
  order = "";
  check((g(), (h(), Math))["abs"](-3) === 3 && order === "gh", 3);
  order = "";
  check((g(), Math).max(arg(1), arg(2)) === 2 && order === "gaa", 4);
  order = "";
  check((g(), JSON).stringify([1]) === "[1]" && order === "g", 5);
  order = "";
  const parse = (g(), JSON).parse;
  check(parse("2") === 2 && order === "g", 6);
  order = "";
  check((g(), Number).isInteger(3) && order === "g", 7);
  order = "";
  const floor = (h(), Math).floor;
  check(floor(1.5) === 1 && order === "h", 8);
  order = "";
  const now = (g(), Temporal).Now.instant();
  const later = (h(), Temporal.Now).instant();
  check(typeof now === "object" && typeof later === "object" && order === "gh", 9);
  return failed;
}
