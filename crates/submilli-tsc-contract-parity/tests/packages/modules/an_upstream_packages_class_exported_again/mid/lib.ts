import { Sub } from "@t/base";

export { Base, Sub } from "@t/base";

export class Below extends Sub {}

export function raise(): number {
  Sub.count = 5;
  return Sub.count;
}
