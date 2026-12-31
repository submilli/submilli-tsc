// result: 1b
// A rest parameter of an interface over a tuple (I-1974, D-1849, INT-460),
// iterated by a `for…of`: its reads are of the interface, whose `iterator` the
// back end calls and an array does not dispatch by (SUB-2877, I-1707).
type Pair = [number, string];
interface Named extends Pair {}
function f(...x: Named): string {
  let all = "";
  for (const part of x) {
    all += part;
  }
  return all;
}
function main(): string {
  return f(1, "b");
}
