// result: 0
// The other side of rows `spread-position-shift` (O-145) and
// `tuple-mutators` (O-123, PRF-007): spreads of a known length before
// arguments of fixed parameters, spreads of any length into an array's
// rest parameter with arguments after them, and writes of a tuple's
// elements by index.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function three(a: number, b: string, c: boolean): string {
  return typeof a + typeof b + typeof c;
}
function tail(a: number, ...rest: (number | string)[]): string {
  return String(a) + rest.join("");
}
class Point {
  constructor(
    readonly x: number,
    readonly y: number,
    readonly name: string,
  ) {}
}
function bounded<T extends [string]>(t: [number, ...T]): string {
  return optional(...t, 5);
}
function optional(a: number, b?: string, c?: number): string {
  return String(a) + String(b) + String(c);
}
function main(): number {
  const pair: [number, string] = [1, "s"];
  check(three(...pair, true) === "numberstringboolean", 1);
  const xs = [3, 9, 4];
  check(Math.max(...xs, 0) === 9 && Math.max(0, ...xs, 11) === 11, 2);
  check(tail(1, ...xs, "x", ...[], "y") === "1394xy", 3);
  const at: [number, number] = [5, 6];
  const point = new Point(...at, "p");
  check(point.x + point.y === 11 && point.name === "p", 4);
  const either: [number, string] | [string, number] = xs.length > 2 ? [1, "u"] : ["u", 1];
  check([...either, true].length === 3, 5);
  pair[0] = 8;
  pair[1] = "t";
  check(pair[0] === 8 && pair[1].length === 1, 6);
  const [first, second] = pair;
  check(first + second.length === 9, 7);
  check(bounded([1, "x"]) === "1x5", 8);
  const lacks: { db: { url: string } } | undefined = xs.length > 5 ? { db: { url: "u" } } : undefined;
  check(((lacks ?? { db: {} }).db.url ?? "none") === "none", 9);
  return failed;
}
