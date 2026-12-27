// result: 8 3 1 4
import { double, three, own } from "../src/more";
import { start } from "@t/geo";

function main(): string {
  return `${double(4)} ${three} ${own()} ${start()}`;
}
