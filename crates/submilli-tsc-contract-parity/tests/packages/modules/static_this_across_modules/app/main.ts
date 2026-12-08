// result: 0
// console: I am base
// console: I am sub
// console: I am sub
import { Base, Sub, described } from "@test/statics";

// The script calls the static through its own class, and through `Sub`,
// a package's class that inherits it, which lists its copy (D-756).
function main(): number {
  console.log(Base.describe());
  console.log(described());
  console.log(Sub.describe());
  return 0;
}
