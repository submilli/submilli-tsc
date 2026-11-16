// result: 0
// A dispatched call (INT-030): an object's field function is read before
// the arguments are evaluated, as JavaScript reads a callee; a group whose
// method takes fewer parameters than the union's signature is passed the
// ones it takes, the others evaluated.
function oldAt(i: number): string {
  return "old";
}
function newAt(i: number): string {
  return "new";
}
type F = { at: (i: number) => string };
function swap(o: F): number {
  o.at = newAt;
  return 0;
}
function pick(x: string | F, o: F): string | undefined {
  return x.at(swap(o));
}
function obj(): string {
  return "obj";
}
function radix(x: number | { toString: () => string }): string {
  return x.toString(16);
}
function hex(x: string | number): string {
  return x.toString(16);
}
function find(x: string | string[]): number {
  return x.indexOf("b", 1) + x.lastIndexOf("a");
}
function main(): number {
  const o: F = { at: oldAt };
  if (pick(o, o) !== "old") return 1;
  if (pick("xyz", o) !== "x") return 2;
  if (radix(255) !== "ff") return 3;
  if (radix({ toString: obj }) !== "obj") return 4;
  if (hex(255) !== "ff" || hex("s") !== "s") return 5;
  if (find("abab") !== 3 || find(["a", "b", "a"]) !== 3) return 6;
  return 0;
}
