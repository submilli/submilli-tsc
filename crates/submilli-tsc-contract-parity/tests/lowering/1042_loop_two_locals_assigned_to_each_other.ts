// result: tt
// Way (a) with no assignment of a variable to itself: the `a` of `a === b`
// is read as `false`.
// In `submilli` mode each read has the type of a finished analysis (row
// `loop-incomplete-narrowing`, O-130, PRF-026), so the script runs as
// JavaScript.
function f(): string {
  let a: string | boolean = false;
  let b: string | boolean = false;
  let k1 = 0;
  while (k1 < 2) {
    k1 = k1 + 1;
    a = b;
    let k2 = 0;
    while (k2 < 2) {
      k2 = k2 + 1;
      if (a === b) {
        b = a;
        b = "t";
      }
    }
  }
  return String(a).concat(String(b));
}
function main(): string {
  return f();
}
