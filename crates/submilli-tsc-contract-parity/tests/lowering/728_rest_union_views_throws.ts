// throws: TypeError: ok
// A failing run in an argument of a generic function's rest of a union
// whose arguments are of no one member (INT-083, I-408, D-485), after a
// spread at a fixed position: the arguments before it evaluated in order,
// the callee never called.
let log = "";
function L<T>(tag: string, v: T): T { log += tag; return v; }
function h<T>(a: T, ...xs: ["a", T] | ["b", T]): string { log += "h"; return xs[0]; }
function key(k: "a" | "b"): "a" | "b" { return k; }
function boom(): number { throw new TypeError(log); }
function main(): string {
  const one: [number] = [7];
  return h(...L("o", one), L("k", key("b")), boom());
}
