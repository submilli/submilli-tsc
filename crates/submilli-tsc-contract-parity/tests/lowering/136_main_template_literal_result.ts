// result: id-1
// A `main` whose result is of a template literal type returns a string.
// Row `main-result-format`: until `3f7ba121` (SUB-2269) the back end's
// entry shim wrote the result by its declared type, and one that is not
// `string` itself as JSON, with its quotes.
function main(): `id-${number}` {
  return "id-1";
}
