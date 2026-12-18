//! Retry policy kept independent of the radio and timers for host tests.

#[derive(Default)]
pub struct Retry {
    failures: u8,
}

impl Retry {
    pub fn after_failure(&mut self) -> u64 {
        let delay = 1_u64 << self.failures;
        self.failures = (self.failures + 1).min(5);
        delay.min(30)
    }

    pub fn connected(&mut self) {
        self.failures = 0;
    }
}

/// Counts associations that recover IPv4 service after its initial acquisition.
#[derive(Default)]
pub struct Reconnections {
    count: u32,
    ever_had_lease: bool,
    association_had_lease: bool,
}

impl Reconnections {
    pub fn associated(&mut self) {
        self.association_had_lease = false;
    }

    pub fn lease_acquired(&mut self) -> u32 {
        if !self.association_had_lease && self.ever_had_lease {
            self.count = self.count.saturating_add(1);
        }
        self.ever_had_lease = true;
        self.association_had_lease = true;
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::{Reconnections, Retry};

    #[test]
    fn backoff_is_bounded_across_repeated_failures() {
        let mut retry = Retry::default();
        let delays: [u64; 8] = core::array::from_fn(|_| retry.after_failure());
        assert_eq!(delays, [1, 2, 4, 8, 16, 30, 30, 30]);
    }

    #[test]
    fn successful_connection_resets_backoff() {
        let mut retry = Retry::default();
        for _ in 0..10 {
            retry.after_failure();
        }
        retry.connected();
        assert_eq!(retry.after_failure(), 1);
        assert_eq!(retry.after_failure(), 2);
    }
    #[test]
    fn counts_only_new_associations_that_restore_ipv4() {
        let mut reconnects = Reconnections::default();
        reconnects.associated();
        assert_eq!(reconnects.lease_acquired(), 0);
        assert_eq!(reconnects.lease_acquired(), 0);
        reconnects.associated(); // No lease.
        reconnects.associated();
        assert_eq!(reconnects.lease_acquired(), 1);
        assert_eq!(reconnects.lease_acquired(), 1);
        reconnects.associated();
        assert_eq!(reconnects.lease_acquired(), 2);
    }
}
