// throws: TypeError
// console: before
// `(e as Error).message` of a value that is no error (a string held as
// `unknown`) fails the cast, where JavaScript reads `undefined` (O-40).
// (A thrown string is I-286's.)
function message(e: unknown): string {
  return (e as Error).message;
}
function main(): number {
  if (message(new TypeError("t")) !== "t") { return 1; }
  console.log("before");
  const n = message("text").length;
  console.log("after");
  return n;
}
