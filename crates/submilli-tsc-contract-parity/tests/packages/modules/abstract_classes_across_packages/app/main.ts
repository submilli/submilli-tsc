// result: area 1|area 3|hello a!|hello hidden|3|true true false true|b
import { Base, Empty, Named, Unit, hidden } from "@test/base";
import { Person, Scaled, Titled, Empty as Nothing } from "@test/mid";

class One extends Unit {}
class Three extends Scaled {}
class Local extends Titled {}
class Bare extends Nothing {}

function main(): string {
  const shapes: Base[] = [new One(), new Three()];
  const person: Named = new Person("a");
  const other = hidden();
  const local = new Local("b");
  const bare: Empty = new Bare();
  const tests = `${person instanceof Named} ${shapes[1] instanceof Unit} ${shapes[0] instanceof Scaled} ${bare instanceof Empty}`;
  return [...shapes.map((shape) => shape.describe()), person.greet(), other.greet(), `${Named.count()}`, tests, local.name].join("|");
}
