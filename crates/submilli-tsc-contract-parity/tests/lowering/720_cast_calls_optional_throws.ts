// throws: TypeError: h
// A failing run in a `?.` call through a cast of a member a primitive has
// as a method (INT-082, I-395, D-483): the receiver evaluated, then the
// argument, which throws.
let log = "";
function logged(): string { return log; }
function H(h: string | { at?: (i: number) => string }): string | { at?: (i: number) => string } { log += "h"; return h; }
function boom(): number { throw new TypeError(logged()); }
function main(): unknown {
  return (H("xy").at as ((i: number) => unknown) | undefined)?.(boom());
}
