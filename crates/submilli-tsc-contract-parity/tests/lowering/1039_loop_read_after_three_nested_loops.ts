// result: 2
// Way (c): the `x` after the loops is read as a `string`, though the
// innermost loop assigned it a number.
// In `submilli` mode each read has the type of a finished analysis (row
// `loop-incomplete-narrowing`, O-130, PRF-026), so the script runs as
// JavaScript.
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
