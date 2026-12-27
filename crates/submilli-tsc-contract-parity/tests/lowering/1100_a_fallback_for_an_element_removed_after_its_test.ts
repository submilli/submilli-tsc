// result: 0
// `q[0] ?? "z"` past a removal of the element TypeScript narrowed by a test:
// the operator takes its right operand, as of an element nothing tested, and
// no missing value is thrown (rows `missing-value` and
// `path-narrowing-across-calls`, PRF-034).
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function main(): number {
  const a: string[] = ["x"];
  if (a[0] === "x") {
    check((a[0] ?? "z") + "!", "x!", 1);
    a.pop();
    check((a[0] ?? "z") + "!", "z!", 2);
  }
  const b: (string | null)[] = ["x"];
  if (b[0] !== null) {
    b.pop();
    check((b[0] ?? "z") + "!", "z!", 3);
  }
  const c: string[] = ["x"];
  if (c[0] === "x") {
    c.length = 0;
    check((c[0] || "z") + "!", "z!", 4);
  }
  const d: (string | null)[] = ["x"];
  if (d[0] !== null) {
    d[1] = null;
    d.shift();
    check((d[0] ?? "z") + "!", "z!", 5);
  }
  const e: { v: number }[] = [{ v: 1 }];
  const k = 0;
  if (e[k] !== undefined) {
    e.pop();
    check((e[k] ?? { v: 9 }).v, 9, 6);
  }
  const f: (string | null)[] = [];
  if (f[0] !== null) {
    check(f[0] ?? "z", "z", 7);
  }
  return failed;
}
