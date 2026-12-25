// throws: TypeError
// console: recv
// A call of a branded primitive's brand's method (`x.m!()` of a `string &
// I`; I-184, INT-042): the primitive has no `m`, so JavaScript calls
// `undefined` and throws `TypeError`, after the receiver. (A required `m`
// is of type `undefined`, whose call is an error, row `brand-member`,
// PRF-027; and `!` is checked where it is written, row `non-null`, O-42,
// before the arguments. The value is a cast's, whose test is the
// primitive's: a brand has no member at run time.)
interface I {
  m?(n: number): number;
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
  return recv(s as string & I).m!(note("arg"));
}
