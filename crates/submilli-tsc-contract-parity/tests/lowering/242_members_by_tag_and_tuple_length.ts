// result: 0
// A type parameter whose bound is a primitive is read by its bound's tag
// in a union, and a tuple's `length` in a union through `Array`'s getter
// (INT-030); a narrowed path through a constant's key is the property's.
function find<T extends string>(x: T | string[]): number {
  return x.indexOf("a");
}
function size<T extends string>(x: T | string[]): number {
  return x.length;
}
function text<T extends number>(x: T | number[]): string {
  return x.toString();
}
function arity(t: [number] | [number, number]): number {
  return t.length;
}
function wide(t: [number, number] | string[]): number {
  return t.length;
}
const K = "a";
function viaConstant(o: { a?: number }): number {
  if (o[K] !== undefined) {
    return o[K] + 1;
  }
  return -1;
}
function main(): number {
  if (find("ba") !== 1 || find(["a"]) !== 0) return 1;
  if (size("abc") !== 3 || size(["a"]) !== 1) return 2;
  if (text(5) !== "5" || text([1, 2]) !== "1,2") return 3;
  if (arity([1, 2]) !== 2 || arity([1]) !== 1) return 4;
  if (wide([1, 2]) !== 2 || wide(["a"]) !== 1) return 5;
  if (viaConstant({ a: 1 }) !== 2 || viaConstant({}) !== -1) return 6;
  return 0;
}
