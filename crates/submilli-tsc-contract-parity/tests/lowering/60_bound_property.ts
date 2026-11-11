// result: 0
// console: 5 0
// A property read through a type parameter's bound.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function size<T extends string>(x: T): number {
  return x.length;
}
function longer<T extends string, U extends string>(a: T, b: U): boolean {
  return a.length > b.length;
}
function main(): number {
  check(size("hello") === 5, 1);
  check(size("") === 0, 2);
  const word: string = "word";
  check(size(word) === 4, 3);
  check(longer("abc", "ab"), 4);
  check(!longer("a", "ab"), 5);
  check(size<string>("typed") === 5, 6);
  console.log(size("hello"), size(""));
  return failed;
}
