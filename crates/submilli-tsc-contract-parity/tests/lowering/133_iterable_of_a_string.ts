// result: 0
// A string is an `Iterable<string>` of the runtime's library, whose
// strings have the method `iterator` (no JavaScript engine has it, so
// node does not run this script): its runtime test names the string among
// the values that carry it, and the value passes through the generic
// identity. Upstream defect, row `interface-carriers`: the method read
// through the interface from the string stops with a cast failure.
function id<T>(x: T): T {
  return x;
}
function main(): number {
  const it: Iterable<string> = "abc";
  id(it).iterator();
  return 0;
}
