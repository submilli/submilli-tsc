// result: 1 1 2 2 5 10 base 7 14 base
import { Base, Other, Sub, bump } from "../src/shapes";

function main(): string {
  const before = `${Sub.count} ${Other.count} ${Sub.twice} ${Other.twice}`;
  bump();
  return `${before} ${Sub.count} ${Sub.twice} ${Sub.label()} ${Other.count} ${Other.twice} ${Other.label()}`;
}
