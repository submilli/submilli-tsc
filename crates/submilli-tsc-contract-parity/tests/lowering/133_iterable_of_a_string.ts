// result: 0
// A string is an `Iterable<string>` of the runtime's library, whose
// strings have the method `iterator` (no JavaScript engine has it, so
// node does not run this script): its runtime test names the string among
// the values that carry it, and the value passes through the generic
// identity. Since INT-030 the method is the string's own, called through
// `String` (a member decided by the value, D-234, D-248); read through the
// interface it stopped with a cast failure (row `interface-carriers`).
function id<T>(x: T): T {
  return x;
}
function main(): number {
  const it: Iterable<string> = "abc";
  id(it).iterator();
  return 0;
}
