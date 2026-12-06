// result: 0
// console: 11
// console: 3
// console: lib:1
// console: a5:2x
// console: lib:1
// console: q:1
// console: hi you
// console: hi me
import { add, Counter, Quiet, greeter } from "@test/opt";

function main(): number {
  console.log(add(1));
  console.log(add(1, 2));
  console.log(new Counter().bump());
  console.log(new Counter("a", 5).bump(2, "x"));
  console.log(Counter.make().bump());
  console.log(new Quiet("q").bump());
  const g = greeter();
  console.log(g.greet());
  console.log(g.greet("me"));
  return 0;
}
