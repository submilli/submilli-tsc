// The runtime's snapshot b1_field_not_found_on_object (P-0333).
function main(): void {
  let p: { x: number; y: number } = { x: 1, y: 2 };
  let z = p.z;
}
