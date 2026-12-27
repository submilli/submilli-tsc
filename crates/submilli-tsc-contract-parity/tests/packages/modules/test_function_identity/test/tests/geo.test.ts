// result: 2 true
import { own } from "../src/more";
import { own as root } from "@t/geo";

function main(): string {
  return `${own()} ${own === root}`;
}
