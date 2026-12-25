// throws: TypeError
// console: 3
// A call of a method that the objects of a union have and its branded
// primitives have not (`x.m!()` of a `(string & I) | I`; I-184, INT-042):
// the dispatch calls the object's method, and throws JavaScript's
// `TypeError` for the string. (The value is a cast's, whose test is
// the primitive's.)
interface I {
  m?(): number;
}
function f(x: (string & I) | I): number {
  return x.m!();
}
function main(): number {
  const s = "a";
  console.log(f({ m: () => 3 }));
  return f(s as string & I);
}
