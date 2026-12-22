// throws: TypeError
// console: 3
// A call of a method that the objects of a union have and its branded
// primitives have not (`x.m!()` of a `(string & I) | I`; I-184, INT-042):
// the dispatch calls the object's method, and throws JavaScript's
// `TypeError` for the string. (The value comes through a guard that does
// not tell the truth: row `user-predicates`, PRF-006, D-296.)
interface I {
  m?(): number;
}
function isI(x: string): x is string & I {
  return x.length > 0;
}
function f(x: (string & I) | I): number {
  return x.m!();
}
function main(): number {
  const s = "a";
  console.log(f({ m: () => 3 }));
  if (isI(s)) {
    return f(s);
  }
  return 0;
}
