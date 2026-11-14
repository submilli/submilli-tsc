// result: 0
// Locals narrowed by a comparison with a literal and with `undefined`,
// and through the operands of `||` and `??`; a global through `||`
// (INT-006).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function pick(): "a" | "b" | 3 {
  return "b";
}
function maybe(n: number): number | undefined {
  if (n > 0) {
    return n;
  }
  return undefined;
}
function text(n: number): string | null {
  if (n > 0) {
    return "t";
  }
  return null;
}
function literal(): string {
  const v: "a" | "b" | 3 = pick();
  if (v === "a") {
    return v;
  }
  if (v !== 3) {
    return v.concat("!");
  }
  return String(v + 1);
}
function absent(n: number): number {
  const v: number | undefined = maybe(n);
  if (v === undefined) {
    return -1;
  }
  return v + 1;
}
function present(n: number): number {
  let v: number | undefined = maybe(n);
  if (v !== undefined) {
    v = v * 2;
    return v;
  }
  return 0;
}
function either(n: number): number {
  const s: string | null = text(n);
  if (s === null || s.length > 5) {
    return 0;
  }
  return s.length;
}
function fallback(n: number): string {
  const s: string | null = text(n);
  const d: string | undefined = n > 1 ? "d" : undefined;
  const r = s ?? d;
  if (r === undefined) {
    return "none";
  }
  return r.concat(".");
}
let flag: string | null = null;
function global(): number {
  if (flag === null || flag.length === 0) {
    flag = "set";
    return 0;
  }
  return flag.length;
}
function main(): number {
  check(literal() === "b!", 1);
  check(absent(0) === -1, 2);
  check(absent(4) === 5, 3);
  check(present(3) === 6, 4);
  check(present(0) === 0, 5);
  check(either(0) === 0, 6);
  check(either(1) === 1, 7);
  check(fallback(0) === "none", 8);
  check(fallback(1) === "t.", 9);
  check(global() === 0, 10);
  check(global() === 3, 11);
  return failed;
}
