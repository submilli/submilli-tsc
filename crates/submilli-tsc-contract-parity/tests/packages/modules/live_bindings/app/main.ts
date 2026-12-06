// result: 3
import { bumpTwice, bump, counter } from "@test/count";

function main(): number {
  const twice = bumpTwice();
  bump();
  return twice + counter - 2;
}
