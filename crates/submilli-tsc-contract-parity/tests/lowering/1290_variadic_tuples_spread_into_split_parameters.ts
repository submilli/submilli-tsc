// result: 0
// A spread of a variadic tuple into fixed parameters and a rest of its
// variadic element's type: the fixed elements fill the parameters, the
// others the rest (INT-126, I-587, D-1349).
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

function apply<A extends Any>(
  fn: (s: string, ...rest: A) => string,
  ...args: [string, ...A]
): string {
  return fn(...args);
}

function two<A extends Any>(
  fn: (s: string, n: number, ...rest: A) => string,
  args: [string, number, ...A],
): string {
  return fn(...args);
}

function before<A extends Any>(
  fn: (b: boolean, s: string, ...rest: A) => string,
  ...args: [string, ...A]
): string {
  return fn(args.length > 2, ...args);
}

function tail<A extends Any>(s: string, ...rest: A): string {
  return s + rest.length + rest.map((x) => String(x)).join("");
}

function declared<A extends Any>(...args: [string, ...A]): string {
  return tail(...args) + "|" + tail<A>(...args);
}

class Held {
  put<A extends Any>(s: string, ...rest: A): string {
    return "m" + tail(s, ...rest);
  }
}

class Made<A extends Any> {
  text: string;
  constructor(s: string, ...rest: A) {
    this.text = "n" + tail(s, ...rest);
  }
}

function method<A extends Any>(h: Held, ...args: [string, ...A]): string {
  return h.put(...args);
}

function made<A extends Any>(...args: [string, ...A]): string {
  return new Made<A>(...args).text;
}

let calls = 0;
function once<A extends Any>(args: [string, ...A]): [string, ...A] {
  calls += 1;
  return args;
}

function evaluated<A extends Any>(...args: [string, ...A]): string {
  return tail(...once<A>(args));
}

function main(): number {
  const xs: number[] = [4, 5];
  const join = (s: string, ...r: number[]): string => s + r.length + r.join("");
  check(apply(join, "a", ...xs) === "a245", 1);
  check(apply(join, "a") === "a0", 2);
  check(apply<[number, boolean]>((s: string, ...r: [number, boolean]) => s + r[0] + r[1], "a", 4, true) === "a4true", 3);
  check(two((s: string, n: number, ...r: string[]) => s + n + r.join(""), ["x", 2, "y", "z"]) === "x2yz", 4);
  check(two((s: string, n: number, ...r: [boolean]) => s + n + r[0], ["x", 2, true]) === "x2true", 5);
  check(before((b: boolean, s: string, ...r: number[]) => "" + b + s + r.length, "x", ...xs) === "truex2", 6);
  check(declared("x", 2, true) === "x22true|x22true", 7);
  check(declared("x") === "x0|x0", 8);
  check(method(new Held(), "x", 2, true) === "mx22true", 9);
  check(made("x", 2, "z") === "nx22z", 10);
  check(evaluated("x", 1, 2, 3) === "x3123" && calls === 1, 11);
  return failed;
}
