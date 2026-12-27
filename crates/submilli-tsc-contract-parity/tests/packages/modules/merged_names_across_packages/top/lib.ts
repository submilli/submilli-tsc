import type { T } from "@t/base";

export { "m-m" as named, class as reserved } from "@t/mid";
export * from "@t/mid";

const T: T = { y: 5 };
export { T as Merged };
