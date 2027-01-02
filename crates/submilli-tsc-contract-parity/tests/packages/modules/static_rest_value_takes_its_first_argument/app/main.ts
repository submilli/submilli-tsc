// result: 1 a|1|bcd 1
import { B } from "@t/b";

function main(): string {
  const count = B.count;
  const text = B.text;
  return `${count("hello")} ${text("a", "bcd")} ${B.count("hello")}`;
}
