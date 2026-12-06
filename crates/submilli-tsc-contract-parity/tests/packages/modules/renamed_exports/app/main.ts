// result: 180
import { twice, double, start, both } from "@test/names";

function main(): number {
  return twice(start) + double(1) - 2 + both() - 1 + 0 * start - 0;
}
