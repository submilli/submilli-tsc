// result: q,true,
// sites: 12, 16
// Way (a): `b = b` before an inner loop, whose read of `b` is a `string`
// though the outer loop's second turn holds `true`.
// Row `loop-incomplete-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(p: number): string {
  let acc = "";
  let b: boolean | string = "q";
  let k1 = 0;
  while (k1 < 2) {
    k1 = k1 + 1;
    b = b;
    let k3 = 0;
    while (k3 < 1) {
      k3 = k3 + 1;
      acc = acc.concat(String(b), ",");
    }
    if (p > 0) {
      b = true;
    }
  }
  return acc;
}
function main(): string {
  return f(3);
}
