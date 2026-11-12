// result: 0
// A union of an interface and `null`: the result of `match`, declared,
// returned and through a generic function, whose result is tested as
// the interface or `null`.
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
function found(text: string, part: string): RegExpMatchArray | null {
  return text.match(part);
}
function main(): number {
  const hit: RegExpMatchArray | null = found("abc", "b");
  const miss = found("abc", "z");
  check(JSON.stringify(hit) === "[\"b\"]", 1);
  check(String(miss) === "null", 2);
  check(JSON.stringify(id(hit)) === "[\"b\"]", 3);
  check(String(id(miss)) === "null", 4);
  return failed;
}
