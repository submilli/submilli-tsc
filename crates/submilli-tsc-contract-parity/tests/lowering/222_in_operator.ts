// result: 0
// `in` (INT-030): whether a value has the property a key names; a number
// key is its name.
type A = { a: number };
type B = { b: string };
function pick(x: A | B): number {
  if ("a" in x) {
    return x.a;
  }
  return x.b.length;
}
function main(): number {
  if (pick({ a: 5 }) !== 5) return 1;
  if (pick({ b: "xyz" }) !== 3) return 2;
  const o: { a?: number } = {};
  if ("a" in o) return 3;
  const p: { a?: number } = { a: undefined };
  if (!("a" in p)) return 4;
  const xs: number[] = [1, 2];
  if (!(0 in xs)) return 5;
  if (5 in xs) return 6;
  if (!("length" in xs)) return 7;
  const r: Record<number, string> = { 1: "x" };
  const one = 1;
  if (!(one in r)) return 8;
  if (2 in r) return 9;
  return 0;
}
