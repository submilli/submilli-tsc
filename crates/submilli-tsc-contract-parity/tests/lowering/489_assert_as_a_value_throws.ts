// throws: assertion failed
// `assert` read as a value and called with a false condition and no
// message throws its default message, as its call does (INT-052).
function main(): number {
  const check = assert;
  check(1 > 2);
  return 0;
}
