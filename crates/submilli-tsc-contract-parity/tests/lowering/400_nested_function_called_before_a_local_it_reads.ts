// throws: ReferenceError
// A nested function called before a `let` of its block that it reads is
// declared throws JavaScript's `ReferenceError` (the local form of the
// operator's O-119; CD-014, INT-040).
function main(): number {
  const first = get();
  function get(): number {
    return value;
  }
  let value = 5;
  return first + value;
}
