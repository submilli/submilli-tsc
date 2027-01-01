// result: 0
// `==` and `!=` compare and narrow as `===` and `!==` in this language
// profile (row `loose-eq-as-strict`, O-11, PRF-003): the lowering writes
// them as `Eq` and `NotEq`, a `typeof x == "string"` as the `===` test,
// and the checker narrows by them as by `===`. The values here are ones
// where JavaScript's `==` and `===` agree (operands of one kind), so the
// result is JavaScript's too.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function narrowed(x: string | number): number {
  if (x == 5) {
    return x + 1;
  }
  return -1;
}
function tagged(x: string | number): string {
  if (typeof x == "string") {
    return x.toUpperCase();
  }
  if ("number" != typeof x) {
    return "never";
  }
  return x.toFixed(1);
}
function excluded(x: "a" | "b"): string {
  if (x != "a") {
    return x;
  }
  return "was a";
}
function main(): number {
  const n: number = 3;
  const m: number = 4;
  check(n == 3, 1);
  check(!(n == m), 2);
  check(n != m, 3);
  check(!(n != 3), 4);
  const s: string = "x";
  check(s == "x", 5);
  check(s != "y", 6);
  const b: bigint = 2n;
  check(b == 2n, 7);
  check(b != 3n, 8);
  const t: boolean = true;
  check(t == true, 9);
  check(narrowed(5) === 6, 10);
  check(narrowed(4) === -1, 11);
  check(tagged("ab") === "AB", 12);
  check(tagged(1.5) === "1.5", 13);
  check(excluded("b") === "b", 14);
  check(excluded("a") === "was a", 15);
  return failed;
}
