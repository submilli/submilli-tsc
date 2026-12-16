// result: 0
// Optional and defaulted parameters of the script's functions (INT-037):
// a call that leaves an argument out passes `undefined`, and a default
// runs in the callee, before its body and at each call, where the
// argument is `undefined`, an explicit one too.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let calls = 0;
function next(): number {
  calls = calls + 1;
  return calls * 10;
}
function optional(a: number, b?: number): number {
  if (b === undefined) {
    return a;
  }
  return a + b;
}
function defaults(a: number, b: number = a + 1, c = next()): number {
  return a + b + c;
}
function lead(a = 1, b: number): number {
  return a + b;
}
function reads(a: number, b = a * 2, c = (): number => a + b): number {
  return c();
}
function later(f = (): number => g, g = 5): number {
  return f();
}
function reassign(x = 1): number {
  x = x + 10;
  return x;
}
function maybe(x: number | undefined = 1): string {
  const first = x;
  x = undefined;
  return String(first) + "," + String(x);
}
function captured(x = 3): () => number {
  return (): number => x * 2;
}
function fresh(xs: number[] = []): number[] {
  xs.push(xs.length);
  return xs;
}
function shaped(o: { a: number; b?: string } = { a: 7 }): string {
  return String(o.a) + (o.b === undefined ? "-" : o.b);
}
function words(s: string = "x", t?: string): string {
  return t === undefined ? s : s + t;
}
function voided(x: void): number {
  return 4;
}
function nullable(x: number | null = null): string {
  return x === null ? "null" : String(x);
}
function main(): number {
  check(optional(1) === 1, 1);
  check(optional(1, 2) === 3, 2);
  check(optional(1, undefined) === 1, 3);
  check(defaults(1) === 1 + 2 + 10, 4);
  check(defaults(1, 5) === 1 + 5 + 20, 5);
  check(defaults(1, undefined, 3) === 1 + 2 + 3, 6);
  check(calls === 2, 7);
  check(lead(undefined, 2) === 3, 8);
  check(lead(5, 2) === 7, 9);
  check(reads(1) === 3, 10);
  check(reads(1, 5) === 6, 11);
  check(later() === 5, 12);
  check(reassign() === 11, 13);
  check(reassign(undefined) === 11, 14);
  check(reassign(2) === 12, 15);
  check(maybe() === "1,undefined", 16);
  check(maybe(4) === "4,undefined", 17);
  check(captured()() === 6, 18);
  check(captured(5)() === 10, 19);
  check(fresh().length === 1 && fresh().length === 1, 20);
  check(fresh([1, 2]).length === 3, 21);
  check(shaped() === "7-", 22);
  check(shaped({ a: 1, b: "z" }) === "1z", 23);
  check(words() === "x" && words("a", "b") === "ab", 24);
  check(voided() === 4, 25);
  check(nullable() === "null" && nullable(undefined) === "null" && nullable(2) === "2", 26);
  return failed;
}
