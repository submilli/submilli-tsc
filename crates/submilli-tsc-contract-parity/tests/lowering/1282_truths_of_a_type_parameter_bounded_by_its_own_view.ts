// result: 0
// A type parameter bounded by a mapped type over itself alone may be any
// primitive, falsy too (PRF-111, I-1469): its truth is its value's.
type M<T> = { [K in keyof T]: T[K] };
function either<T extends Readonly<T>>(t: T, d: string): string {
  return String(t || d);
}
function below<T extends Readonly<T>, U extends T>(t: U, d: string): string {
  return String(t || d);
}
function partial<T extends Partial<T>>(t: T): string {
  return t ? "yes" : "no";
}
function own<T extends M<T> | { a: number }>(t: T): boolean {
  return !t;
}
function main(): number {
  if (either<number>(0, "d") + either<number>(4, "d") + either<string>("", "e") !== "d4e") return 1;
  if (below<number, number>(0, "d") + below<number, 3>(3, "d") !== "d3") return 2;
  if (partial<string>("") + partial<string>("x") + partial({ a: 1 }) !== "noyesyes") return 3;
  if (!own<number>(0) || own<number>(1) || own({ a: 0 })) return 4;
  return 0;
}
