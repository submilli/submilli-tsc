// result: 16
// console: red other
import { Color, Tree, weight, name } from "@test/kinds";

function main(): number {
  const t: Tree = { value: 1, kids: [{ value: 2, kids: [] }, { value: 3, kids: [] }] };
  console.log(name(Color.Red) + " " + name(Color.Green));
  return weight(t) + Color.Green + Color.Red + 5;
}
