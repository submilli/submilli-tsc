// throws: TypeError
import { load } from "@t/ov";

function main(): string {
  const typed: (value: unknown) => number = load;
  if (typed(1) !== 1) {
    return "no";
  }
  return `${typed("a")}`;
}
