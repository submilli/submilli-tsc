// result: 0
// A primitive held at an object type that TypeScript assigns it to (row
// `object-type-truthiness`, O-131, PRF-016): in `submilli` mode such a
// type has `{}`'s type facts, so `!`, `||`, `&&`, a condition and `typeof`
// take such a value as the primitive it may be. The programs the row
// recorded (its detector's `tests/causes/object-type-truthiness/` until
// PRF-016), each declared at the type the row gives (the pin's narrower
// type is a type error there).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface E {}
function pick(s: String, d: string): string {
  return String(s || d);
}
function either<T extends Number>(n: T, d: T): string {
  return String(n || d);
}
function kind(h: Number | string): string | Number {
  if (typeof h === "object") {
    return "object";
  }
  return h;
}
function kindOf<T extends Number>(n: T | string): string {
  if (typeof n === "object") {
    return "o";
  }
  if (typeof n === "string") {
    return "s";
  }
  return "other";
}
function not(n: Number): string {
  return String(!n);
}
function or(n: Number, b: boolean): string {
  if (n || b) {
    return "then";
  }
  return "else";
}
function and(n: Number, y: string): Number | string {
  return n && y;
}
function notEmpty(e: E): string {
  return String(!e);
}
function after(n: Number): string {
  if (n) {
    return "t";
  }
  const m = n;
  return String(m);
}
function main(): number {
  check(pick("", "d") === "d", 1);
  check(pick("s", "d") === "s", 2);
  check(either(0, 7) === "7", 3);
  check(either(3, 7) === "3", 4);
  check(String(kind(5)) === "5", 5);
  check(kind("a") === "a", 6);
  check(kindOf(0) === "other", 7);
  check(kindOf("x") === "s", 8);
  check(not(0) === "true", 9);
  check(not(2) === "false", 10);
  check(or(0, false) === "else", 11);
  check(or(1, false) === "then", 12);
  check(String(and(0, "y")) === "0", 13);
  check(and(1, "y") === "y", 14);
  check(notEmpty(0) === "true", 15);
  check(notEmpty("") === "true", 16);
  check(notEmpty(1) === "false", 17);
  check(after(0) === "0", 18);
  check(after(4) === "t", 19);
  return failed;
}
