// result: 0
// A failed cast names the enum of a declaration's member and not its values
// (I-1015): an interface's, a class's field's, one inside an alias that names
// itself, a map's value. The error of a use of a local that holds a `JSON.stringify` of no
// text says why there is none, and the repair (I-1018). JavaScript checks no
// cast, and gives `undefined` for the text: the errors are Submilli's.
let failures = 0;
function check(message: string, expected: string): void {
  if (message !== expected) {
    console.log(message);
    failures++;
  }
}
function message(run: () => void): string {
  try {
    run();
    return "no error";
  } catch (e) {
    return e instanceof Error ? e.message : "not an error";
  }
}
enum Color { Red = "red", Blue = "blue" }
enum Level { Low, High }
interface P { color: Color }
interface Q { level?: Level; inner: P }
class Box<T> { constructor(public held: T) {} }
type Tree = { c: Color; kids: Tree[] };
function main(): number {
  const green: unknown = JSON.parse('{"color":"green"}');
  check(message(() => { green as P; }), 'type mismatch: expected P, got object at $["color"] (expected Color, got string)');
  const red: unknown = JSON.parse('{"color":"red"}');
  check((red as P).color, "red");
  const level: unknown = JSON.parse('{"level":7,"inner":{"color":"red"}}');
  check(message(() => { level as Q; }), 'type mismatch: expected Q, got object at $["level"] (expected Level, got number)');
  const inner: unknown = JSON.parse('{"level":1,"inner":{"color":"green"}}');
  check(message(() => { inner as Q; }), 'type mismatch: expected Q, got object at $["inner"]["color"] (expected Color, got string)');
  const tree: unknown = JSON.parse('{"c":"red","kids":[{"c":"green","kids":[]}]}');
  check(message(() => { tree as Tree; }), 'type mismatch: expected Tree, got object at $["kids"][0]["c"] (expected Color, got string)');
  const map: unknown = new Map([["a", "green"]]);
  check(message(() => { map as Map<string, Color>; }), 'type mismatch: expected Map<string, Color>, got object at $[0]["value"] (expected Color, got string)');
  const box: unknown = new Box("green");
  check(message(() => { box as Box<Color>; }), 'type mismatch: expected Box<Color>, got object at $["held"] (expected Color, got string)');
  const none: unknown = undefined;
  check(
    message(() => { const s = JSON.stringify(none); String(s.length); }),
    "`s` is missing: `JSON.stringify(none)` on line 45 found no value: `undefined` and a function have no JSON text; check the value first, or use `JSON.stringify(value) ?? …`",
  );
  check(message(() => { const s = JSON.stringify(red); String(s.length); }), "no error");
  return failures;
}
