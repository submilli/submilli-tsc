// throws: TypeError
// console: recv
// console: arg
// A call of a branded primitive's brand's method (`x.m()` of a `string &
// I`; I-184, INT-042): the primitive has no `m`, so JavaScript calls
// `undefined` and throws `TypeError`, after the receiver and the
// arguments. (The value comes through a guard that does not tell the
// truth, row `user-predicates`, which PRF-006 rejects (D-296): a program
// of the subset makes such a value no other way without `as`.)
interface I {
  m(n: number): number;
}
function isI(x: string): x is string & I {
  return x.length > 0;
}
function note(s: string): number {
  console.log(s);
  return 1;
}
function recv(s: string & I): string & I {
  console.log("recv");
  return s;
}
function main(): number {
  const s = "a";
  if (isI(s)) {
    return recv(s).m(note("arg"));
  }
  return 0;
}
