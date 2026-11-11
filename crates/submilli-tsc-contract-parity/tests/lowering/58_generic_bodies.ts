// result: 0
// console: 5 kept
// A generic function's body holds, passes and returns values of its
// type parameters.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
let calls = 0;
function id<T>(x: T): T {
  calls = calls + 1;
  return x;
}
function twice<T>(x: T): T {
  const once = id(x);
  let again = id(once);
  again = id(again);
  return again;
}
function choose<T>(a: T, b: T, takeFirst: boolean): T {
  if (takeFirst) {
    return a;
  }
  return b;
}
function repeat<T>(x: T, times: number): T {
  let i = 0;
  let value = x;
  while (i < times) {
    value = id(value);
    i = i + 1;
  }
  return value;
}
function main(): number {
  check(twice(5) === 5, 1);
  check(calls === 3, 2);
  check(twice("kept") === "kept", 3);
  check(choose<number>(1, 2, true) === 1, 4);
  check(choose<number>(1, 2, false) === 2, 5);
  check(choose<string>("a", "b", false) === "b", 6);
  check(repeat(9, 4) === 9, 7);
  check(calls === 10, 8);
  console.log(twice(5), twice("kept"));
  return failed;
}
