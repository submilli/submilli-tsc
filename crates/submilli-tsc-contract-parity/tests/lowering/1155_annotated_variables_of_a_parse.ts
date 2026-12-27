// result: 0
// A direct `JSON.parse` call initializes an annotated `const` or `let`
// (row `typed-json-slot`, O-114, PRF-009): the value is tested against the
// annotation as a cast tests it, by name and by a literal key, in
// parentheses, through a pattern, in a loop's head and at the top level.
// The `TypeError` of a value of another type is the runtime's own (row
// `checked-as`): JavaScript checks nothing.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Report {
  title: string;
  scores: number[];
  note?: string;
}
type Shape = { kind: "circle"; r: number } | { kind: "square"; side: number };
const TOP: Report = JSON.parse('{"title":"top","scores":[1,2]}');
let count: number = JSON["parse"]("3");
function thrown(f: () => void): string {
  try {
    f();
    return "passed";
  } catch (e) {
    return e.name;
  }
}
function area(text: string): number {
  const shape: Shape = (JSON.parse(text));
  return shape.kind === "circle" ? shape.r : shape.side * shape.side;
}
function main(): number {
  check(TOP.title === "top" && TOP.scores.length === 2 && TOP.note === undefined, 1);
  count += 1;
  check(count === 4, 2);
  check(area('{"kind":"circle","r":2}') === 2 && area('{"kind":"square","side":3}') === 9, 3);
  const { title, scores: [first] }: Report = JSON.parse('{"title":"t","scores":[7]}');
  check(title === "t" && first === 7, 4);
  let total = 0;
  for (let i: number = JSON.parse("0"); i < 3; i++) {
    total += i;
  }
  check(total === 3, 5);
  const byKey: Record<string, number | null> = JSON.parse('{"a":1,"b":null}');
  check(byKey["a"] === 1 && byKey["b"] === null, 6);
  const held: unknown = JSON.parse("5");
  check(held === 5, 7);
  let again: number[] = JSON.parse("[1]");
  again = [2, 3];
  check(again.length === 2, 8);
  check(thrown(() => { const n: number = JSON.parse('"a"'); }) === "TypeError", 9);
  check(thrown(() => { const r: Report = JSON.parse('{"title":"t"}'); }) === "TypeError", 10);
  check(thrown(() => { const s: Shape = JSON.parse('{"kind":"circle"}'); }) === "TypeError", 11);
  check(thrown(() => { const n: number = JSON.parse("{"); }) === "SyntaxError", 12);
  return failed;
}
