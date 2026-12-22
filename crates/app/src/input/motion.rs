use super::key::{Code, Key};

/// A move through a list or a scrolling view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Down,
    Up,
    HalfPageDown,
    HalfPageUp,
    PageDown,
    PageUp,
    First,
    Last,
}

/// Keys typed so far that don't mean anything yet: a count, or half of `gg`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MotionParser {
    count: Option<usize>,
    is_after_g: bool,
}

const MAX_COUNT: usize = 9_999;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parsed {
    /// The key belongs to a motion that isn't finished.
    Pending,
    Motion {
        motion: Motion,
        count: Option<usize>,
    },
    /// The key is no motion.
    Other,
}

impl MotionParser {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Whether the next key belongs to what was typed so far, like the second
    /// `g`.
    pub fn is_mid_sequence(&self) -> bool {
        self.is_after_g
    }

    pub fn push(&mut self, key: Key) -> Parsed {
        if let Some(digit) = key.typed().and_then(|character| character.to_digit(10)) {
            let digit = digit as usize;
            if digit > 0 || self.count.is_some() {
                let count = self.count.unwrap_or(0) * 10 + digit;
                self.count = Some(count.min(MAX_COUNT));
                self.is_after_g = false;
                return Parsed::Pending;
            }
        }
        if key == Key::plain(Code::Char('g')) && !self.is_after_g {
            self.is_after_g = true;
            return Parsed::Pending;
        }
        let motion = self.motion_for(key);
        let count = self.count;
        self.reset();
        motion.map_or(Parsed::Other, |motion| Parsed::Motion { motion, count })
    }

    fn motion_for(&self, key: Key) -> Option<Motion> {
        if self.is_after_g {
            return (key == Key::plain(Code::Char('g'))).then_some(Motion::First);
        }
        let is_plain = !key.alt && !key.command && !key.shift;
        let motion = match key.code {
            Code::Char('d') if key.ctrl => Motion::HalfPageDown,
            Code::Char('u') if key.ctrl => Motion::HalfPageUp,
            Code::Char('f') if key.ctrl => Motion::PageDown,
            Code::Char('b') if key.ctrl => Motion::PageUp,
            _ if key.ctrl => return None,
            Code::Char('j') | Code::Down => Motion::Down,
            Code::Char('k') | Code::Up => Motion::Up,
            Code::Char('G') | Code::End => Motion::Last,
            Code::Home => Motion::First,
            Code::PageDown => Motion::PageDown,
            Code::PageUp => Motion::PageUp,
            _ => return None,
        };
        is_plain.then_some(motion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(keys: &str) -> Vec<Parsed> {
        let mut parser = MotionParser::default();
        keys.split(' ')
            .map(|name| parser.push(Key::parse(name).unwrap()))
            .filter(|parsed| *parsed != Parsed::Pending)
            .collect()
    }

    fn motion(motion: Motion, count: Option<usize>) -> Parsed {
        Parsed::Motion { motion, count }
    }

    #[test]
    fn a_count_goes_before_a_motion() {
        assert_eq!(parse("1 0 j"), [motion(Motion::Down, Some(10))]);
        assert_eq!(parse("5 G"), [motion(Motion::Last, Some(5))]);
        assert_eq!(parse("3 g g"), [motion(Motion::First, Some(3))]);
        assert_eq!(parse("ctrl-d"), [motion(Motion::HalfPageDown, None)]);
    }

    #[test]
    fn a_zero_alone_is_not_a_count() {
        assert_eq!(parse("0 j"), [Parsed::Other, motion(Motion::Down, None)]);
    }

    #[test]
    fn a_broken_sequence_starts_over() {
        assert_eq!(parse("g x j"), [Parsed::Other, motion(Motion::Down, None)]);
        assert_eq!(parse("5 x j"), [Parsed::Other, motion(Motion::Down, None)]);
    }
}
