export type * from "@t/base";
export { C as Value } from "@t/base";

import { C } from "@t/base";

export function make(): C {
  return new C();
}
