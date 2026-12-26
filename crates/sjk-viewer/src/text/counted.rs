//! A count in words, its unit singular for one: "1 frag", "20 frags".

use std::fmt;

/// `0` of the unit `1`, whose plural takes an s ("minute", "duel win").
#[derive(Clone, Copy, Debug)]
pub(crate) struct Counted<'a>(pub(crate) i64, pub(crate) &'a str);

impl fmt::Display for Counted<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(count, unit) = *self;
        let plural = if count == 1 { "" } else { "s" };
        write!(formatter, "{count} {unit}{plural}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_is_singular() {
        assert_eq!(Counted(1, "duel win").to_string(), "1 duel win");
        assert_eq!(Counted(0, "frag").to_string(), "0 frags");
        assert_eq!(Counted(20, "minute").to_string(), "20 minutes");
    }
}
