// result: 0
// A property read with an optional chain through a type parameter's
// bound, which holds no null or undefined: the read never short-circuits.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function size<T extends string>(x: T): number {
  return x?.length;
}
function main(): number {
  check(size("four") === 4, 1);
  check(size("") === 0, 2);
  const s: string = "abc";
  check(size(s) === 3, 3);
  return failed;
}
