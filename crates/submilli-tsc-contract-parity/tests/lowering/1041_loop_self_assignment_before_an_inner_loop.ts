// result: q,true,
// Way (a): `b = b` before an inner loop, whose read of `b` is a `string`
// though the outer loop's second turn holds `true`.
// In `submilli` mode each read has the type of a finished analysis (row
// `loop-incomplete-narrowing`, O-130, PRF-026), so the script runs as
// JavaScript.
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
