// result: 0
// A member of a type parameter's value made non-nullable (`t!`, `T & {}`,
// INT-073, I-258): read through its view as the type parameter's
// constraint, as a `T` is viewed through its bound: an array's methods,
// the script's interface's method and field (read and written), a map's,
// a written `T & {}` (a parameter's too, I-312), a field's function, and
// a constraint a string is a value of (told apart by the value).
interface M { k: number; m(): number }
function a<T extends number[] | undefined>(t: T): number { return t!.indexOf(3); }
function b<T extends number[] | undefined>(t: T): number { return t!.push(4); }
function c<T extends number[]>(t: T): number { return (t as T & {}).indexOf(3); }
function d<T extends M | undefined>(t: T): number { return t!.m() + t!.k; }
function e<T extends string[] | undefined>(t: T): boolean { return t!.includes("b"); }
function f<T extends number[] | undefined>(t: T): string { return t!.map((x) => x * 2).join(","); }
function w<T extends M | undefined>(t: T): number { t!.k = 5; return t!.k; }
function g<T extends Map<string, number> | undefined>(t: T): number { return t!.get("a") ?? -1; }
function h<T extends { f: (x: number) => number } | undefined>(t: T): number { return t!.f(4); }
function i<T extends M>(x: T & {}): number { return x.k; }
function p<T extends number[] | string | undefined>(t: T): string { const { length } = t!; return t!.length + t!.toString() + length; }
function main(): number {
  if (a([1, 2, 3]) !== 2) return 1;
  if (b([1, 2, 3]) !== 4) return 2;
  if (c([1, 2, 3, 4]) !== 2) return 3;
  if (d({ k: 1, m: () => 7 }) !== 8) return 4;
  if (!e(["a", "b"])) return 5;
  if (f([1, 2]) !== "2,4") return 6;
  if (w({ k: 1, m: () => 0 }) !== 5) return 7;
  const map = new Map<string, number>();
  map.set("a", 3);
  if (g(map) !== 3) return 8;
  if (h({ f: (x: number) => x + 1 }) !== 5) return 9;
  if (i({ k: 6, m: () => 0 }) !== 6) return 10;
  if (p([1, 2]) !== "21,22" || p("xyz") !== "3xyz3") return 11;
  return 0;
}
