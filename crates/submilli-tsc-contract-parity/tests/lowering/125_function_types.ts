// result: 0
// Function types whose parameters and results are unions and arrays, and
// the forms a signature only declares: an optional and a rest parameter,
// a type guard.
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
function at(s: string): string | undefined {
  return s.at(0);
}
function apply(f: (s: string) => string | undefined, s: string): string | undefined {
  return f(s);
}
function shapeOf(f: (a: number, b?: string, ...rest: number[]) => void, g: (x: unknown) => x is string): number {
  return 3;
}
function lengths(of: string[]): number[] | undefined {
  return undefined;
}
function main(): number {
  check(String(apply(at, "xyz")) === "x", 1);
  check(String(apply(at, "")) === "undefined", 2);
  const held: (s: string) => string | undefined = at;
  check(String(held("q")) === "q", 3);
  check(String(lengths("a".split(""))) === "undefined", 4);
  const again = id<(s: string) => string | undefined>(at);
  check(String(again("r")) === "r", 5);
  return failed;
}
