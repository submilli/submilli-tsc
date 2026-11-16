// result: 0
// Members of a union decided by the value (INT-030): a dispatch by the
// value's `typeof`, each group's read or method.
type P = { k: "p"; v: number };
type Q = { k: "q"; v: string };
function len(x: string | string[]): number {
  return x.length;
}
function find(x: string | string[]): number {
  return x.indexOf("b");
}
function tail(x: string | number[]): number {
  return x.slice(1).length;
}
function value(x: P | Q): number {
  const v = x.v;
  return typeof v === "number" ? v : v.length;
}
function text(x: string | number | boolean): string {
  return x.toString();
}
function size(x: Uint8Array | string): number {
  return x.length;
}
const held: string | string[] = ["a", "b", "c"];
const heldLength = held.length;
function main(): number {
  if (len("abc") !== 3) return 1;
  if (len(["a", "b"]) !== 2) return 2;
  if (find("abc") !== 1) return 3;
  if (find(["a", "b"]) !== 1) return 4;
  if (tail("abc") !== 2) return 5;
  if (tail([1, 2, 3, 4]) !== 3) return 6;
  if (value({ k: "p", v: 4 }) !== 4) return 7;
  if (value({ k: "q", v: "ab" }) !== 2) return 8;
  if (text(5) !== "5") return 9;
  if (text("x") !== "x") return 10;
  if (text(true) !== "true") return 11;
  if (size(new Uint8Array(4)) !== 4) return 12;
  if (size("abcde") !== 5) return 13;
  if (heldLength !== 3) return 14;
  return 0;
}
