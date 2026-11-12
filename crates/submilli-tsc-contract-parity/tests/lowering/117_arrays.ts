// result: 0
// Arrays and their read-only views: declared, passed, returned, through a
// generic function, and the array's own methods and `length`, with an
// argument of the element type, a rest parameter and an array result.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function size(xs: string[]): number {
  return xs.length;
}
function joined(xs: readonly string[]): string {
  return xs.join("+");
}
function main(): number {
  const parts: string[] = "a,b,c".split(",");
  check(size(parts) === 3, 1);
  check(joined(parts) === "a+b+c", 2);
  check(parts.indexOf("b") === 1, 3);
  check(parts.includes("c"), 4);
  check(!parts.includes("z"), 5);
  check(parts.slice(1).join("") === "bc", 6);
  check(parts.concat(parts).length === 6, 7);
  check(parts.push("d", "e") === 5, 8);
  check(parts.join("") === "abcde", 9);
  check(id(parts).length === 5, 10);
  check(JSON.stringify(parts.reverse()) === "[\"e\",\"d\",\"c\",\"b\",\"a\"]", 11);
  return failed;
}
