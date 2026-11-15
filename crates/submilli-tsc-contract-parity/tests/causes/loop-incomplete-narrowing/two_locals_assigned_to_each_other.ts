// result: tt
// sites: 16, 17, 22
// Way (a) with no assignment of a variable to itself: the `a` of `a === b`
// is read as `false`.
// Row `loop-incomplete-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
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
