// result: 0t
import { get, tag } from "@test/e";

function main(): string {
  return `${get()}${tag().label}`;
}
