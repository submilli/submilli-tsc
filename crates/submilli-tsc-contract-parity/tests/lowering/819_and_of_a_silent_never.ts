// result: s77
// The silent `never` of row `loop-incomplete-narrowing`: `x! && g()`,
// whose left operand the pin types `never` though it holds a number,
// keeps both operands (D-665), so it runs as JavaScript; it was lowered
// as its left operand, all the pin's type holds (D-228). Since PRF-026
// `submilli` mode reads `x!` at the finished analysis's type (O-130).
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
