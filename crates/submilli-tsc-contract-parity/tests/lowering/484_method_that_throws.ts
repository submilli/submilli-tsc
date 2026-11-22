// throws: SyntaxError
// console: before
// Methods (INT-039): a method's body runs when it is called, and what it
// throws leaves the call that called it.
interface Reader {
  read(text: string): number;
}
function main(): number {
  const r: Reader = {
    read(text) {
      const value = JSON.parse(text);
      return typeof value === "number" ? value : 0;
    },
  };
  console.log("before");
  const n = r.read("{");
  console.log("after");
  return n;
}
