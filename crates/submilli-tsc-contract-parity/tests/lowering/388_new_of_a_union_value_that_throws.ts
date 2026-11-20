// throws: SyntaxError
// console: callee
// console: argument
// A `new` of a value of a union of constructor types (INT-043, CD-015)
// whose constructor throws: `RegExp` of a pattern it rejects, after the
// callee and the argument are evaluated (the console's lines).
function source(text: string): string {
  console.log("argument");
  return text;
}
function pick(c: typeof RegExp | typeof TextEncoder): typeof RegExp | typeof TextEncoder {
  console.log("callee");
  return c;
}
function main(): number {
  const r = new (pick(RegExp))(source("("));
  return String(r).length;
}
