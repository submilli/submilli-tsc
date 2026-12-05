// result: xundefined|yundefined
// A function whose last parameter is optional held at a function type of
// fewer parameters, called directly and as a dispatched field of a union
// (row `optional-function-at-fewer-parameters`, SUB-2436, I-248: the back
// end threw until `465e9495`, INT-091's re-pin): JavaScript leaves the
// optional parameter `undefined`.
function call(f: (s: number) => string): string {
  return f(1);
}
type V =
  | { f: (s: readonly string[]) => string }
  | { f: (s: readonly string[], n?: number) => string };
function main(): string {
  const g: (s: number, n?: number) => string = (s, n) => "x" + String(n);
  const v: V = { f: (s: readonly string[], n?: number) => s.join("") + String(n) };
  return call(g) + "|" + v.f(["y"]);
}
