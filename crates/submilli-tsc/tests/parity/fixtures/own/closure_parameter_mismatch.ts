// A closure whose parameter's type is not the expected function type's.
function each(f: (x: number) => void) {}
each((x: string) => {});
