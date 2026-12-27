// result: 0
// A failed cast's error names the enum it tests for, not its members' values,
// as upstream's front end names it (its `reduce_enums_to_members`; D-1059).
// The message is the runtime's own (rows `checked-as` and `cast-targets`):
// JavaScript checks no cast.
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
enum Color { Red = "red", Blue = "blue" }
enum One { Red = "red" }
enum Level { Low, High }
function thrown(f: () => void): string {
  try {
    f();
    return "passed";
  } catch (e) {
    return e.message;
  }
}
function names(message: string, name: string): boolean {
  return message.includes("expected " + name) && !message.includes("blue");
}
function main(): number {
  const green: unknown = JSON.parse('{"color":"green"}');
  check(names(thrown(() => { green as { color: Color }; }), "Color,"), true, 1);
  check(names(thrown(() => { green as { color: One }; }), "One,"), true, 2);
  check(names(thrown(() => { green as { color: Level }; }), "Level,"), true, 3);
  check(names(thrown(() => { JSON.parse('["green"]') as Color[]; }), "Color,"), true, 4);
  check(names(thrown(() => { JSON.parse('["green"]') as Color | Color[]; }), "Color"), true, 8);
  const red = JSON.parse('{"color":"red","level":1}') as { color: Color; level: Level };
  check(red.color, Color.Red, 5);
  check(red.level, Level.High, 6);
  check((JSON.parse("0") as Level), Level.Low, 7);
  return failed;
}
