// result: 0
// Expressions whose only checks are questions TypeScript asks (INT-006,
// D-230): `relay` and `later` are declared after their callers and have
// no return type, so the caller's check infers it, walks the flow to an
// assignment of a generic call and resolves that call there; the
// statement's own check takes the signature that was kept and checks the
// arguments no more. The other branch of a returned conditional, and
// `%=` on an operand no value reaches.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function pick<T>(a: T, b: T): T {
  return a;
}
function second<T>(a: T | number, b: T): T {
  return b;
}
function first(): string {
  return relay(true);
}
function relay(c: boolean) {
  let w: string | number = 0;
  w = pick("a", "b");
  return String(w);
}
function loops(): string {
  return later(true).concat("|", later(false));
}
function later(c: boolean) {
  let x: string | number | null = "a";
  let w: string | number = 0;
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      w = 1;
    }
    if (typeof x === "number") {
      w = second(x!, 7);
      return String(w);
    }
    if (c) {
      x = 5;
    }
  }
  return "end";
}
function other(c: boolean): number | string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      return c ? "z" : x!;
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function rest(y: 1 | 2): number {
  let n = 7;
  if (y === 1 || y === 2) {
    return 0;
  }
  n %= y;
  return n;
}
function main(): number {
  check(first() === "a", 1);
  check(loops() === "7|end", 2);
  check(other(true) === "z", 3);
  check(other(false) === "sss", 4);
  check(rest(1) === 0, 5);
  check(rest(2) === 0, 6);
  return failed;
}
