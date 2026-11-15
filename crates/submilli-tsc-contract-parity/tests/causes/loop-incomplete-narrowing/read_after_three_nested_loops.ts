// result: 2
// sites: 21, 24
// Way (c): the `x` after the loops is read as a `string`, though the
// innermost loop assigned it a number.
// Row `loop-incomplete-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(): string {
  let x: string | number | null = "a";
  let y: string | number | null = 2;
  let i = 0;
  while (i < 3) {
    i = i + 1;
    let k1 = 0;
    while (k1 < 2) {
      k1 = k1 + 1;
      let k2 = 0;
      while (k2 < 3) {
        k2 = k2 + 1;
        x = y;
      }
    }
    if (typeof x === "string") {
    }
  }
  return String(x);
}
function main(): string {
  return f();
}
