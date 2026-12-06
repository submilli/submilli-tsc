// result: 0
// console: I am base
// console: base
// console: x
// console: base
// console: I am base
import { Base } from "@test/base";

class Plain extends Base {}

function main(): number {
  console.log(Base.describe());
  console.log(Plain.label);
  Plain.label = "x";
  console.log(Plain.label);
  console.log(Base.label);
  console.log(Base.describe());
  return 0;
}
