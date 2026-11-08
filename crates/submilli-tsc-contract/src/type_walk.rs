//! Lazy depth-first measurement shared by types and surface annotations.

use std::collections::TryReserveError;

use crate::type_size::TypeExtent;

/// `children` yields the reverse of declaration order, preserving the former
/// eager LIFO walk. Only ancestor iterators are retained, never a child frontier.
pub(crate) fn measure<'a, T, I: Iterator<Item = &'a T>>(
    root: &'a T,
    max_nodes: u64,
    max_depth: u32,
    children: impl Fn(&'a T) -> I,
) -> Result<TypeExtent, TryReserveError> {
    let mut extent = TypeExtent::default();
    let mut ancestors = Vec::new();
    let mut current = Some((root, 1u32));
    while let Some((node, depth)) = current.take() {
        extent.nodes = extent.nodes.saturating_add(1);
        extent.depth = extent.depth.max(depth);
        if extent.nodes > max_nodes || extent.depth > max_depth {
            return Ok(extent);
        }
        let mut descendants = children(node);
        if let Some(child) = descendants.next() {
            reserve_frame(&mut ancestors)?;
            ancestors.push((descendants, depth));
            current = Some((child, depth.saturating_add(1)));
            continue;
        }
        while let Some((siblings, parent_depth)) = ancestors.last_mut() {
            if let Some(sibling) = siblings.next() {
                current = Some((sibling, parent_depth.saturating_add(1)));
                break;
            }
            ancestors.pop();
        }
    }
    Ok(extent)
}

fn reserve_frame<T>(frames: &mut Vec<T>) -> Result<(), TryReserveError> {
    if frames.len() == frames.capacity() {
        frames.try_reserve(1)?;
    }
    Ok(())
}
