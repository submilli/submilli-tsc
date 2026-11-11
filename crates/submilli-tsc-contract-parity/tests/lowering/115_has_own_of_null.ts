// throws: TypeError
// Object.hasOwn of `null` is a TypeError: `null` has no properties, own
// or not. Upstream defect, row `has-own-null`: the back end throws an
// `Error`.
function main(): string {
  return String(Object.hasOwn(JSON.parse("null"), "a"));
}
