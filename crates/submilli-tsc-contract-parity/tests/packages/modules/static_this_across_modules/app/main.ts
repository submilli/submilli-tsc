// result: 0
// console: I am base
// console: I am sub
import { Base, described } from "@test/statics";

// The script calls the static through its own class only: through `Sub`,
// a package's class that inherits it, is a planned refusal (INT-135).
function main(): number {
  console.log(Base.describe());
  console.log(described());
  return 0;
}
