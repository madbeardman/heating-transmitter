/// Formats elapsed time for a fixed-width display. Hours wrap at 100.
pub fn clock_digits(seconds: u64) -> [u8; 8] {
    let mut digits = *b"00:00:00";
    let hours = (seconds / 3_600) % 100;
    let minutes = (seconds / 60) % 60;
    let seconds = seconds % 60;

    for (offset, value) in [(0, hours), (3, minutes), (6, seconds)] {
        digits[offset] = b'0' + (value / 10) as u8;
        digits[offset + 1] = b'0' + (value % 10) as u8;
    }
    digits
}

#[cfg(test)]
mod tests {
    use super::clock_digits;

    #[test]
    fn zero_and_padding() {
        assert_eq!(clock_digits(0), *b"00:00:00");
        assert_eq!(clock_digits(3_662), *b"01:01:02");
    }

    #[test]
    fn minutes_and_hours_roll_over() {
        assert_eq!(clock_digits(59), *b"00:00:59");
        assert_eq!(clock_digits(60), *b"00:01:00");
        assert_eq!(clock_digits(3_599), *b"00:59:59");
        assert_eq!(clock_digits(3_600), *b"01:00:00");
    }

    #[test]
    fn wraps_the_two_digit_hour_field() {
        assert_eq!(clock_digits(359_999), *b"99:59:59");
        assert_eq!(clock_digits(360_000), *b"00:00:00");
    }
}
