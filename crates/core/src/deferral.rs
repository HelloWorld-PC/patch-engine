//! Deferral logic: how many times a user may postpone an update.

/// Tracks how many deferrals a user has used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deferral {
    pub max: u32,
    pub used: u32,
}

impl Deferral {
    pub fn new(max: u32) -> Self {
        Self { max, used: 0 }
    }

    /// Whether the user may still defer.
    pub fn can_defer(&self) -> bool {
        self.used < self.max
    }

    /// Use one deferral. Returns false when none are left.
    pub fn defer(&mut self) -> bool {
        if !self.can_defer() {
            return false;
        }
        self.used += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_out_of_deferrals() {
        let mut d = Deferral::new(1);
        assert!(d.defer());
        assert!(!d.defer());
        assert!(!d.can_defer());
    }
}
