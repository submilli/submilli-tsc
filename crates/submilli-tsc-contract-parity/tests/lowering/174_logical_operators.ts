// result: 0
// `&&`, `||`, `??` and `? :` on values of any type (INT-006): each gives
// one of its operands, evaluates the right one only when JavaScript
// does, and narrows the reads of its right operand and its branches.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function or(a: string | null, b: string): string {
  return a || b;
}
function and(a: string | null, b: number): number | string | null {
  return a && b;
}
function coalesce(a: number | null | undefined, b: number): number {
  return a ?? b;
}
function pick(c: boolean, a: string, b: number): string | number {
  return c ? a : b;
}
function len(a: string | null): number {
  return a !== null && a.length > 1 ? a.length : -1;
}
function first(a: string | undefined, b: string | undefined): string {
  return a ?? b ?? "none";
}
function either(a: number | null, b: number | null): number {
  if (a === null || b === null) {
    return -1;
  }
  return a + b;
}
function both(a: number | null, b: number | null): number {
  if (a !== null && b !== null) {
    return a * b;
  }
  return -1;
}
let calls = 0;
function bump(v: boolean): boolean {
  calls = calls + 1;
  return v;
}
function main(): number {
  check(or("a", "b") === "a", 1);
  check(or("", "b") === "b", 2);
  check(or(null, "b") === "b", 3);
  check(and("a", 1) === 1, 4);
  check(and("", 1) === "", 5);
  check(and(null, 1) === null, 6);
  check(coalesce(0, 5) === 0, 7);
  check(coalesce(null, 5) === 5, 8);
  check(coalesce(undefined, 5) === 5, 9);
  check(pick(true, "a", 1) === "a", 10);
  check(pick(false, "a", 1) === 1, 11);
  check(len("abc") === 3, 12);
  check(len("a") === -1, 13);
  check(len(null) === -1, 14);
  check(first(undefined, "b") === "b", 15);
  check(first("a", "b") === "a", 16);
  check(first(undefined, undefined) === "none", 17);
  check(either(1, 2) === 3, 18);
  check(either(null, 2) === -1, 19);
  check(both(3, 4) === 12, 20);
  check(both(3, null) === -1, 21);
  check((bump(false) && bump(true)) === false, 22);
  check(calls === 1, 23);
  check((bump(true) || bump(false)) === true, 24);
  check(calls === 2, 25);
  check((bump(true) ? bump(false) : bump(true)) === false, 26);
  check(calls === 4, 27);
  return failed;
}
