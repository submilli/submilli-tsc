// result: 0
// Globals of the script narrowed at the top level and in a function
// (INT-006): a `const` by its initializer, a `let` by its assignments, a
// boolean by an assignment in a branch; and globals whose value the
// checker cannot know, narrowed by `typeof`, by a comparison with `null`,
// in a `while` condition, by `??` and by their truth.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const name: string | null = "abc";
const size = name.length;
let count: number | undefined = undefined;
count = 4;
const doubled = count * 2;
let label: string | number = "x";
const before = label.length;
label = 2;
const after = label + 1;
const flag: boolean = size > 2;
let state = false;
if (flag) {
  state = true;
}
const seen = state ? 1 : 0;
const text: string | number = JSON.parse("\"bee\"") === "bee" ? "bee" : 3;
const textSize = typeof text === "string" ? text.length : text;
let limit: number | null = JSON.parse("3") === 3 ? 3 : null;
const room = limit !== null ? limit + 1 : 0;
let steps = 0;
while (limit !== null && limit > 0) {
  steps = steps + 1;
  limit = limit - 1;
}
const maybe: string | undefined = JSON.parse("1") === 1 ? "x" : undefined;
const shown = maybe ?? "none";
const truthy = maybe ? maybe.length : -1;
function inside(): number {
  if (typeof text === "string") {
    return text.length;
  }
  return text;
}
function main(): number {
  check(textSize === 3, 6);
  check(room === 4, 7);
  check(steps === 3, 8);
  check(shown === "x", 9);
  check(truthy === 1, 10);
  check(inside() === 3, 11);
  check(size === 3, 1);
  check(doubled === 8, 2);
  check(before === 1, 3);
  check(after === 3, 4);
  check(seen === 1, 5);
  return failed;
}
