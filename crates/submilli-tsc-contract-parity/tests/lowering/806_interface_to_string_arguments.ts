// result: tq
// A call of an interface's `toString` passes its argument. Row
// `interface-to-string-arguments` (I-508): the back end runs the method
// without it (SUB-2579).
interface T1 { toString(x?: string): string }
function f(u: T1): string { return u.toString("q"); }
function main(): string {
  const a: T1 = { toString(x?: string): string { return "t" + (x ?? ""); } };
  return f(a);
}
