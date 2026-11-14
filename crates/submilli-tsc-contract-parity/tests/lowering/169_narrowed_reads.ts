// result: 0
// Reads the checker narrowed (INT-006): each is the plain read cast to
// the narrowed type. A parameter and a local narrowed by a comparison
// with `null` and `undefined`, by `typeof`, in the `else` branch, in a
// loop, by an assignment and an initializer, in nested conditions, after
// a reassignment under a check, as the target of a compound assignment,
// to a literal, and a function value that is called once narrowed.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function elseBranch(x: string | number): number {
  if (typeof x === "string") {
    return x.length;
  } else {
    return x * 2;
  }
}
function loop(limit: number | null): number {
  let total = 0;
  let i = 0;
  while (limit !== null && i < limit) {
    total = total + limit;
    i = i + 1;
  }
  return total;
}
function assigned(): number {
  let x: string | number | null = null;
  let seen = 0;
  if (x === null) {
    seen = seen + 1;
  }
  x = "abc";
  seen = seen + x.length;
  x = 10;
  seen = seen + x;
  return seen;
}
function initialized(): number {
  const s: string | undefined = "abcd";
  let n: number | undefined = 2;
  return s.length + n;
}
function nested(a: string | null, b: number | undefined): number {
  if (a !== null) {
    if (b !== undefined) {
      return a.length + b;
    }
    return a.length;
  }
  if (b === undefined) {
    return -1;
  }
  return b;
}
function reassign(x: number | null): number {
  if (x === null) {
    x = 5;
  }
  return x + 1;
}
function compound(x: number | null): number {
  if (x !== null) {
    x %= 3;
    return x;
  }
  return -1;
}
function literal(x: number): number {
  if (x === 3) {
    return x + 1;
  }
  return x;
}
function callee(f: (() => number) | null): number {
  if (f !== null) {
    return f();
  }
  return 0;
}
function seven(): number {
  return 7;
}
function main(): number {
  check(elseBranch("abc") === 3, 1);
  check(elseBranch(4) === 8, 2);
  check(loop(3) === 9, 3);
  check(loop(null) === 0, 4);
  check(assigned() === 14, 5);
  check(initialized() === 6, 6);
  check(nested("ab", 1) === 3, 7);
  check(nested("ab", undefined) === 2, 8);
  check(nested(null, undefined) === -1, 9);
  check(nested(null, 9) === 9, 10);
  check(reassign(null) === 6, 11);
  check(reassign(1) === 2, 12);
  check(compound(7) === 1, 13);
  check(compound(null) === -1, 14);
  check(literal(3) === 4, 15);
  check(literal(2) === 2, 16);
  check(callee(seven) === 7, 17);
  check(callee(null) === 0, 18);
  return failed;
}
