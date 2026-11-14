// result: 0
// `typeof x` compared with each tag (INT-006), either side first, by
// `===` and `!==`, on a value of `unknown`, of a union and of a type
// parameter, with the reads each test narrows. `"symbol"` is a tag no
// value has.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function one(): number {
  return 1;
}
function tag(x: unknown): string {
  if (typeof x === "undefined") {
    return "undefined";
  }
  if (typeof x === "number") {
    return "number";
  }
  if ("string" === typeof x) {
    return "string";
  }
  if (typeof x === "boolean") {
    return "boolean";
  }
  if (typeof x === "function") {
    return "function";
  }
  if (typeof x === "bigint") {
    return "bigint";
  }
  if (typeof x === "symbol") {
    return "symbol";
  }
  if (typeof x === "object") {
    return "object";
  }
  return "?";
}
function notNumber(x: string | number): boolean {
  return typeof x !== "number";
}
function size(x: string | number | string[]): number {
  if (typeof x === "string") {
    return x.length;
  }
  if (typeof x === "number") {
    return x;
  }
  return x.length * 100;
}
function notSymbol(x: string | number): boolean {
  return typeof x !== "symbol";
}
function generic<T>(x: T): number {
  if (typeof x === "string") {
    return 1;
  }
  if (typeof x === "number") {
    return 2;
  }
  return 3;
}
function main(): number {
  check(tag(undefined) === "undefined", 1);
  check(tag(1) === "number", 2);
  check(tag(NaN) === "number", 3);
  check(tag("s") === "string", 4);
  check(tag(true) === "boolean", 5);
  check(tag(one) === "function", 6);
  check(tag(null) === "object", 7);
  check(tag("a".split("")) === "object", 8);
  check(tag(BigInt(1)) === "bigint", 9);
  check(notNumber("a"), 10);
  check(!notNumber(1), 11);
  check(size("abc") === 3, 12);
  check(size(7) === 7, 13);
  check(size("a,b".split(",")) === 200, 14);
  check(notSymbol("a"), 15);
  check(generic("a") === 1, 16);
  check(generic(1) === 2, 17);
  check(generic(true) === 3, 18);
  check(tag(console) === "object", 19);
  check(tag(String) === "function", 21);
  return failed;
}
