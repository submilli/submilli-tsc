// throws: TypeError: x
// A failing run after a default that reads an earlier name of its pattern
// (INT-073, I-301).
function id<T>(x: T): T { return x; }
function main(): number {
  const [s, t = id(s)] = id(["x"]);
  throw new TypeError(`${t}`);
}
