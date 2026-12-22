// result: toto
// Way (c), read at the head of the outer loop: the `x` of `if (x)` is read
// as a `number`.
// In `submilli` mode each read has the type of a finished analysis (row
// `loop-incomplete-narrowing`, O-130, PRF-026), so the script runs as
// JavaScript.
function f(n: number, p: number | null): string {
  let acc = "";
  let x: string | number | null = p === null ? n : p;
  let i = 0;
  while (i < 2) {
    i = i + 1;
    if (x) {
      acc = acc.concat("t");
    }
    let j = 0;
    while (j < 3) {
      j = j + 1;
      let k = 0;
      while (k < 3) {
        k = k + 1;
        x = acc;
      }
    }
    if (typeof x !== "object") {
      acc = acc.concat("o");
    } else {
      continue;
    }
  }
  return acc;
}
function main(): string {
  return f(5, 5);
}
