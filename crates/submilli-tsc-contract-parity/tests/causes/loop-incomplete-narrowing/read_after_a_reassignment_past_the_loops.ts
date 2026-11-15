// result: q,true,z
// sites: 13, 17
// Way (a), as `self_assignment_before_an_inner_loop.ts`, with a read after
// a reassignment past the loops: that read takes the assigned type, so it
// is no site of the cause.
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
  b = "z";
  acc = acc.concat(b);
  return acc;
}
function main(): string {
  return f(3);
}
