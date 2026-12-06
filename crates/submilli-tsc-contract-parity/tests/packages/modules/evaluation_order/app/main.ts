// result: 123
// console: c
// console: b
// console: a
// console: lib
// console: main
import { total } from "@test/order";

function main(): number {
  console.log("main");
  return total({ n: 100 });
}
