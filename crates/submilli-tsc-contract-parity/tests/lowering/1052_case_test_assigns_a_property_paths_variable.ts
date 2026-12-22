// result: ystring
// A `case` test assigns `o`: `o.a`, narrowed to a `number` before the
// `switch`, has its declared type in the clause and past the `switch`
// (row `case-test-assignment`, O-187, PRF-026).
function main(): string {
  let k = 0;
  let o: { a: string | number } = { a: 1 };
  let acc = "";
  if (typeof o.a === "number") {
    switch (k) { case (o = { a: "y" }, 0): acc = acc.concat(String(o.a)); break; }
    acc = acc.concat(typeof o.a);
  }
  return acc;
}
