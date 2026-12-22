// result: 0
// A computed enum member of the value `NaN` is falsy, as any `number` may
// be (row `nan-literal-truthiness`, O-191; PRF-027).
let failed = 0;
function check(got: string, want: string, id: number): void {
  if (got !== want) {
    console.log(String(id).concat(": ", got));
    if (failed === 0) {
      failed = id;
    }
  }
}
enum E { A = 0 / 0, B = 1 }
function and(e: E, y: string): string { return String(e && y); }
function or(e: E, d: string): string { return String(e || d); }
function not(e: E.A): string { return String(!e); }
function test(e: E): string {
  if (e) {
    return "t";
  }
  return "f";
}
function loop(e: E): string {
  let n = 0;
  while (e) {
    n = n + 1;
    if (n > 2) {
      break;
    }
  }
  return String(n);
}
function choose(e: E): string { return e ? "t" : "f"; }
function andAssign(e: E): string { let x: E | number = e; x &&= 7; return String(x); }
function orAssign(e: E): string { let x: E | number = e; x ||= 7; return String(x); }
function literal(e: E.A, y: string): string { return String(e && y).concat(String(e || y)); }
function main(): number {
  check(and(E.A, "y").concat(and(E.B, "y")), "NaNy", 1);
  check(or(E.A, "d").concat(or(E.B, "d")), "d1", 2);
  check(not(E.A), "true", 3);
  check(test(E.A).concat(test(E.B)), "ft", 4);
  check(loop(E.A).concat(loop(E.B)), "03", 5);
  check(choose(E.A).concat(choose(E.B)), "ft", 6);
  check(andAssign(E.A).concat(andAssign(E.B)), "NaN7", 7);
  check(orAssign(E.A).concat(orAssign(E.B)), "71", 8);
  check(literal(E.A, "q"), "NaNq", 9);
  return failed;
}
