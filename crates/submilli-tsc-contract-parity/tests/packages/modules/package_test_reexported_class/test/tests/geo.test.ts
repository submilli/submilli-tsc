// result: 4 true true base 1 2 3 true 5
import { Renamed, C, double, counter, step, "b-b" as Text, "p-p" as Own } from "../src/more";
import { C as Base, double as own, Both } from "@t/base";

function main(): string {
  const c: Base = new Renamed(4);
  const u: unknown = new C(1);
  const both: Text = Both;
  const plain: Own = Own;
  const before = counter;
  step();
  return `${c.get()} ${u instanceof Base} ${double === own} ${Renamed.label()} ${before} ${counter} ${both.x} ${Text === Both} ${plain.x}`;
}
