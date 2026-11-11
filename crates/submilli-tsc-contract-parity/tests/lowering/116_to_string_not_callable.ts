// throws: TypeError
// String of an object whose own `toString` is no function is a TypeError:
// the conversion skips a `toString` it cannot call, and the object's
// `valueOf` gives the object, no primitive. Upstream defect, row
// `to-string-not-callable`: the back end gives `[object Object]`.
function main(): string {
  return String(JSON.parse("{\"toString\":1}"));
}
