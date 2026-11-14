// result: 0
// `??`, `||` and `&&` whose right operand TypeScript leaves out of the
// expression's type (INT-006): a left operand that is never nullish,
// never falsy or never truthy where the expression is. The expression is
// its left operand; beside each, the same operator with a left operand
// that may give way to the right one.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function coalesce(s: string | null): number {
  if (s === null) {
    return 0;
  }
  const t = s ?? 5;
  return t.length;
}
function orTruthy(b: boolean): number {
  if (b) {
    const t = b || 5;
    return t ? 1 : 2;
  }
  return 0;
}
function andFalse(): number {
  const off = false;
  const t = off && 7;
  return t ? 1 : 2;
}
function orLiteral(s: string, n: number): number {
  if (s === "t") {
    const t = s || n;
    return t.length;
  }
  return -1;
}
function andNull(n: number | null): number {
  if (n === null) {
    const t = n && "x";
    return t === null ? 1 : 2;
  }
  return n;
}
function live(s: string, n: number | null): string {
  const a = s || "empty";
  const b = n ?? 7;
  const c = s && b;
  return a.concat(String(b), String(c));
}
function main(): number {
  check(coalesce("abc") === 3, 1);
  check(coalesce(null) === 0, 2);
  check(orTruthy(true) === 1, 3);
  check(orTruthy(false) === 0, 4);
  check(andFalse() === 2, 5);
  check(orLiteral("t", 4) === 1, 6);
  check(orLiteral("u", 4) === -1, 7);
  check(andNull(null) === 1, 8);
  check(andNull(3) === 3, 9);
  check(live("s", null) === "s77", 10);
  check(live("", 2) === "empty2", 11);
  return failed;
}
