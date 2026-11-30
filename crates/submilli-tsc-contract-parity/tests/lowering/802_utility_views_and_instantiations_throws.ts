// throws: Error: boom 4
// console: 3
// console: 7
// A failing run through INT-100's forms: a member of a utility over a
// type parameter of a primitive's bound and of a generic mapped type of the
// script read, then an instantiation of an interface's generic call
// signature calls a function that throws (I-500, I-497, I-470).
type M<T> = { [K in keyof T]: T[K] };
interface Gen {
  <T>(x: T): T;
}
function stringLength<T extends string>(o: Readonly<T>): number {
  return o.length ?? 0;
}
function mapped<T extends { w: number }>(o: M<T>): number {
  return o.w;
}
function viaInterface(h: Gen): number {
  const k = h<number>;
  return k(4);
}
function boom<T>(x: T): T {
  throw new Error("boom " + String(x));
}
function main(): number {
  console.log(String(stringLength("abc")));
  console.log(String(mapped({ w: 7 })));
  return viaInterface(boom);
}
