// result: 0
// A clause that runs into the next is TypeScript's TS7029 in submilli mode
// (INT-008, `noFallthroughCasesInSwitch`); `// @ts-ignore` above each one
// suppresses it, so the program runs as JavaScript runs it.
// The narrowing in a `case` (INT-055): a discriminated union by its tag,
// by an element of a tuple, `typeof`, `switch (true)`, a clause that runs
// on with the union of what reaches it, the values a `switch` without
// `default` leaves after it, a function whose `switch` covers every value
// with no `default`, an expression label.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Shape =
  | { kind: "circle"; radius: number }
  | { kind: "square"; side: number }
  | { kind: "rect"; w: number; h: number };
function area(s: Shape): number {
  switch (s.kind) {
    case "circle":
      return 3 * s.radius * s.radius;
    case "square":
      return s.side * s.side;
    case "rect":
      return s.w * s.h;
  }
}
function describe(v: string | number | boolean): string {
  switch (typeof v) {
    case "string":
      return "s" + v.length;
    case "number":
      return "n" + v.toFixed(1);
    default:
      return v ? "yes" : "no";
  }
}
function sign(n: number): string {
  switch (true) {
    case n < 0:
      return "-";
    case n > 0:
      return "+";
    default:
      return "0";
  }
}
type Pair = [0, string] | [1, number];
function pair(p: Pair): string {
  switch (p[0]) {
    case 0:
      return p[1].toUpperCase();
    case 1:
      return (p[1] + 1).toString();
  }
}
function runsOn(s: Shape): number {
  let n = 0;
  switch (s.kind) {
    // @ts-ignore
    case "square":
      n += s.side;
    case "rect":
      n += s.kind.length;
      break;
    default:
      n = s.radius;
  }
  return n;
}
function after(k: "a" | "b" | "c"): string {
  switch (k) {
    case "a":
      return "first";
    case "b":
      break;
    default:
      return "other";
  }
  return k;
}
const big = 10;
function threshold(n: 5 | 10): string {
  switch (n) {
    case big:
      return "big";
    default:
      return "small" + n;
  }
}
function main(): number {
  check(area({ kind: "circle", radius: 2 }) === 12, 1);
  check(area({ kind: "square", side: 3 }) === 9, 2);
  check(area({ kind: "rect", w: 2, h: 5 }) === 10, 3);
  check(describe("abc") === "s3" && describe(2) === "n2.0", 4);
  check(describe(true) === "yes" && describe(false) === "no", 5);
  check(sign(-3) === "-" && sign(4) === "+" && sign(0) === "0", 6);
  check(pair([0, "x"]) === "X" && pair([1, 4]) === "5", 7);
  check(runsOn({ kind: "square", side: 2 }) === 8, 8);
  check(runsOn({ kind: "rect", w: 1, h: 1 }) === 4, 9);
  check(runsOn({ kind: "circle", radius: 7 }) === 7, 10);
  check(after("a") === "first" && after("b") === "b" && after("c") === "other", 11);
  check(threshold(10) === "big" && threshold(5) === "small5", 12);
  return failed;
}
