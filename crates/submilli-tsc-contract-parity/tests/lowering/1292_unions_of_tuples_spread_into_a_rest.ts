// result: 0
// A spread of a union of tuples into a rest of a type parameter's type, or
// of a variadic tuple's (INT-126, I-591, D-1348).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}

type Any = readonly unknown[];
type U = [0] | [1, string];

function count<A extends Any>(...a: A): number {
  return a.length;
}

function shown<A extends Any>(s: string, ...a: A): string {
  return s + a.map((x) => String(x)).join("");
}

function pick(b: boolean): U {
  return b ? [0] : [1, "a"];
}

let calls = 0;
function counted(b: boolean): U {
  calls += 1;
  return pick(b);
}

class Take<A extends Any> {
  n: number;
  constructor(...a: A) {
    this.n = a.length;
  }
  put<B extends Any>(...b: B): string {
    return this.n + shown("p", ...b);
  }
}

function main(): number {
  check(count(...pick(true)) === 1, 1);
  check(count(...pick(false)) === 2, 2);
  check(count<U>(...pick(false)) === 2, 3);
  check(shown("s", ...pick(true)) === "s0", 4);
  check(shown<U>("s", ...pick(false)) === "s1a", 5);
  check(new Take(...pick(false)).n === 2, 6);
  check(new Take<U>(...pick(true)).put(...pick(false)) === "1p1a", 7);
  check(count(...counted(false)) === 2 && calls === 1, 8);
  return failed;
}
