// result: 1 1 1 | 1 5 5 7 9 | sub own
import { Again, Base, Below } from "@t/far";
import { raise, Sub } from "@t/mid";

class Mine extends Again {}

function main(): string {
  const before = `${Sub.count} ${Again.count} ${Mine.count}`;
  raise();
  Mine.count = 7;
  Below.count = 9;
  return `${before} | ${Base.count} ${Sub.count} ${Again.count} ${Mine.count} ${Below.count} | ${new Again().name()} ${Again.label}`;
}
