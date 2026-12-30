//! Opaque, space-padded LCD cells. All callers use single-byte font characters.

pub fn padded<const WIDTH: usize>(text: &str) -> [u8; WIDTH] {
    let mut cells = [b' '; WIDTH];
    cells[..text.len()].copy_from_slice(text.as_bytes());
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorter_values_replace_the_entire_previous_field() {
        for (old, new) in [
            ("Fully charged", "75%"),
            ("100%", "25%"),
            ("Battery", "USB"),
            ("Unknown", "USB"),
            ("255.255.255.255", "-"),
        ] {
            let mut field = padded::<15>(old);
            assert!(field[new.len()..].iter().any(|&b| b != b' '));
            field.copy_from_slice(&padded::<15>(new));
            assert_eq!(&field[..new.len()], new.as_bytes());
            assert!(field[new.len()..].iter().all(|&b| b == b' '));
        }
    }
}
