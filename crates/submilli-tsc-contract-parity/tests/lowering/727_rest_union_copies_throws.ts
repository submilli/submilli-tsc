// throws: TypeError: ab
// A failing run in a spread of a value of a union of tuples into a rest
// parameter of a union (INT-083, I-409, D-485): the arguments before it
// evaluated, the callee never called.
let log = "";
function L<T>(tag: string, v: T): T { log += tag; return v; }
function w(...xs: [number, number] | [number, string, string]): number { log += "w"; return xs.length; }
function boom(): [number] | [string, string] { log += "b"; throw new TypeError(log); }
function main(): number {
  return w(L("a", 1), ...boom());
}
