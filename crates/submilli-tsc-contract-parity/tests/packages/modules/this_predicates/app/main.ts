// result: 5 0 2 7
import { Shape, Round } from "@test/shapes";
import { radiusOf, forcedRadius } from "@test/geometry";

function main(): string {
  const round: Shape = new Round(5);
  const square: Shape = new Shape("square");
  const own: Shape = new Round(2);
  const local = own.isRound() ? own.radius : -1;
  return `${radiusOf(round)} ${radiusOf(square)} ${local} ${forcedRadius(new Round(7))}`;
}
