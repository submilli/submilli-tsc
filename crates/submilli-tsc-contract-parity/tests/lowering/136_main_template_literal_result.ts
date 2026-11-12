// result: id-1
// A `main` whose result is of a template literal type returns a string.
// Upstream defect, row `main-result-format`: the back end's entry shim
// writes the result by its declared type, and one that is not `string`
// itself as JSON, with its quotes.
function main(): `id-${number}` {
  return "id-1";
}
