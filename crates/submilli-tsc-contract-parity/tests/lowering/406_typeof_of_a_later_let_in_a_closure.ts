// throws: ReferenceError
// `typeof` of a `let` read in a closure called before the `let` is
// declared throws JavaScript's `ReferenceError` too (CD-014, INT-040).
function main(): string {
  const f = (): string => typeof late;
  const r = f();
  let late = 1;
  return r + String(late);
}
