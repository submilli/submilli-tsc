// result: 1,2|12|3number|1string|n2,ab|10|2|2|2|2|2
// Rest parameters of a union of tuples or arrays, of an intersection
// with an array, of a generic intersection or union instance, of a
// generic mapped or conditional type (INT-072, D-456, I-250): a call packs
// its arguments into the member they are a value of, or the part.
function union(...xs: [number] | [string, string]): number { return xs.length; }
function arrays(...xs: number[] | [string]): string { return String(xs.length) + typeof xs[0]; }
function reads(...xs: [number] | [string, string]): string {
  if (xs.length === 1) return "n" + (xs[0] + 1);
  return xs[0] + xs[1];
}
function sum(...xs: number[] & { tag?: 1 }): number { let s = 0; for (const x of xs) s += x; return s; }
function genericIntersection<T extends number[]>(...xs: T & { tag?: 1 }): number { return xs.length; }
function genericUnion<T extends [number] | [string, string]>(...xs: T): number { return xs.length; }
function readonly<T extends unknown[]>(...xs: Readonly<T>): number { return xs.length; }
function params<F extends (...a: number[]) => number>(fn: F, ...args: Parameters<F>): number { return args.length; }
function subtype<T extends number[], U extends T>(f: (...ys: T) => number, xs: U): number { return f(...xs); }
function main(): string {
  const closure = (...xs: [number] | [string, string]): number => xs.length;
  const ys = [1, 2, 3];
  return [
    union(1) + "," + union("a", "b"),
    String(closure(1) * 10 + closure("a", "b")),
    arrays(1, 2, 3),
    arrays("a"),
    reads(1) + "," + reads("a", "b"),
    String(sum(...ys) + sum(4)),
    String(genericIntersection(1, 2)),
    String(genericUnion<[number] | [string, string]>("a", "b")),
    String(readonly(1, "a")),
    String(params((...a: number[]) => a[0] + a[1], 1, 2)),
    String(subtype((...zs: number[]) => zs.length, [1, 2])),
  ].join("|");
}
