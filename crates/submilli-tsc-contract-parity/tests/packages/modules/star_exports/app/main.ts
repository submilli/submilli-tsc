// result: 1303
import { first, second, shared, deep } from "@test/stars";

function main(): number {
  return first() + second() + shared() + deep;
}
