// No overload of `pick` takes a boolean: TS2769, each overload's signature.
declare function pick(a: string): string;
declare function pick(a: number): number;
pick(true);
