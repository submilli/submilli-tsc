// result: 7 3
import { format, parse } from "@t/ov";

function main(): string {
  return `${parse("7")} ${format("abc")}`;
}
