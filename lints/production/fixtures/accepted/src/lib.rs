//! Code the production gate must accept: the compile-time assertion
//! exemption, and assertions and prints inside `#[cfg(test)]` code.

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(size_of::<u32>() == 4);

pub fn width() -> usize {
    size_of::<u32>()
}

#[cfg(test)]
mod tests {
    #[test]
    fn width_is_four() {
        assert_eq!(super::width(), 4);
        println!("width checked");
    }
}
