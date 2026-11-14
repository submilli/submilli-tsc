// throws: SyntaxError
// console: 3
// A run that fails inside a narrowed branch (INT-006): the branch reads
// the narrowed text, prints its length and parses it.
function parse(text: string | null): number {
  if (text === null) {
    return 0;
  }
  console.log(text.length);
  const value = JSON.parse(text);
  return typeof value === "number" ? value : -1;
}
function main(): number {
  return parse(null) + parse("{x}");
}
