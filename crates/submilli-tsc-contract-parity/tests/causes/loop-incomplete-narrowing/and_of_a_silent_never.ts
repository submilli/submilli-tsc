// result: s77
// sites: 19
// The silent `never`: `x! && g()` lowered as its left operand, all the
// pin's type holds.
// Row `loop-incomplete-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function g(): number {
  return 7;
}
function f(c: boolean): string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      acc = acc.concat(String(x! && g()));
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function main(): string {
  return f(true);
}
