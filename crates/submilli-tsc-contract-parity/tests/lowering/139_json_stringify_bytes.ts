// result: {"0":1,"1":2,"2":3}
// A typed array is written by `JSON.stringify` as an object of its
// indices. Upstream defect, row `json-stringify-collections`: the back
// end writes the bytes as a base64 string.
function main(): string {
  return JSON.stringify(Uint8Array.of(1, 2, 3));
}
