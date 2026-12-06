import { Base } from "./base";

export class Sub extends Base {
  static label: string = "sub";
}

export function described(): string {
  return Sub.describe();
}
