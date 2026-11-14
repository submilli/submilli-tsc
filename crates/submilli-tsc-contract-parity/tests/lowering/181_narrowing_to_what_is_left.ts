// result: 0
// What a chain of checks leaves (INT-006): `never` once every member is
// ruled out, the other literal, `false` after `true`, a string after an
// early return on a falsy value, the operands of `? :`, two names
// compared with each other, a narrowed receiver of a method, a narrowed
// value assigned to a wider variable, and an operator on a read of
// `never`, which no run reaches.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function exhaustive(x: string | number): number {
  if (typeof x === "string") {
    return 1;
  } else if (typeof x === "number") {
    return 2;
  }
  const rest: never = x;
  return rest;
}
function literal(x: "a" | "b"): string {
  if (x === "a") {
    return "is a";
  }
  const b: "b" = x;
  return b;
}
function flag(b: boolean): number {
  if (b === true) {
    return 1;
  }
  const f: false = b;
  return f ? 2 : 3;
}
function early(x: string | null | undefined): number {
  if (!x) {
    return -1;
  }
  return x.length;
}
function ternary(x: string | null): number {
  return x === null ? 0 : x.length;
}
function same(a: string | number, b: string | boolean): number {
  if (a === b) {
    return a.length + b.length;
  }
  return -1;
}
function upper(x: string | null): string {
  if (x !== null) {
    return x.toUpperCase();
  }
  return "none";
}
function widen(x: string | null): string | number {
  let y: string | number = 0;
  if (x !== null) {
    y = x;
  }
  return y;
}
function afterAll(x: 1 | 2): number {
  if (x === 1) {
    return 10;
  }
  if (x === 2) {
    return 20;
  }
  return x + 1;
}
function negated(x: 3): number {
  if (x === 3) {
    return 1;
  }
  return -x;
}
function compared(x: 1 | 2): boolean {
  if (x === 1) {
    return true;
  }
  if (x === 2) {
    return false;
  }
  return x < 3;
}
function main(): number {
  check(afterAll(1) + afterAll(2) === 30, 20);
  check(negated(3) === 1, 21);
  check(compared(1) && !compared(2), 22);
  check(exhaustive("a") === 1, 1);
  check(exhaustive(1) === 2, 2);
  check(literal("a") === "is a", 3);
  check(literal("b") === "b", 4);
  check(flag(true) === 1, 5);
  check(flag(false) === 3, 6);
  check(early("abc") === 3, 7);
  check(early("") === -1, 8);
  check(early(null) === -1, 9);
  check(early(undefined) === -1, 10);
  check(ternary("ab") === 2, 11);
  check(ternary(null) === 0, 12);
  check(same("ab", "ab") === 4, 13);
  check(same("ab", "cd") === -1, 14);
  check(same(1, true) === -1, 15);
  check(upper("ab") === "AB", 16);
  check(upper(null) === "none", 17);
  check(widen("s") === "s", 18);
  check(widen(null) === 0, 19);
  return failed;
}
