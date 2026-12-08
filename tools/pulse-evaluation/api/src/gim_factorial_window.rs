//! Operator window over a fixed nonclinical virtual comparison.
pub const SCHEMA: &str = "simumonde-gim-factorial-window-request-v1";
pub const MAX_DOCUMENT: usize = 180;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Window {
    start: u16,
    end: u16,
}

impl Window {
    pub fn parse(raw: &[u8]) -> Option<Self> {
        if raw.len() > MAX_DOCUMENT {
            return None;
        }
        let mut lines = std::str::from_utf8(raw)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if lines.next()? != SCHEMA
            || lines.next()? != "profiles\tHealthy\tT1DM"
            || lines.next()? != "arms\tcontrol\tsource-event"
        {
            return None;
        }
        let mut selected = lines.next()?.split('\t');
        if selected.next()? != "window-minute" {
            return None;
        }
        let start = minute(selected.next()?)?;
        let end = minute(selected.next()?)?;
        (start < end && selected.next().is_none() && lines.next().is_none())
            .then_some(Self { start, end })
    }

    pub fn start(self) -> u16 {
        self.start
    }

    pub fn end(self) -> u16 {
        self.end
    }

    pub fn samples(self) -> u16 {
        self.end - self.start + 1
    }
}

fn minute(raw: &str) -> Option<u16> {
    if raw.is_empty()
        || raw.len() > 3
        || !raw.bytes().all(|b| b.is_ascii_digit())
        || (raw.len() > 1 && raw.starts_with('0'))
    {
        return None;
    }
    let val = raw.parse::<u16>().ok()?;
    (val <= 300).then_some(val)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn document(window: &str) -> String {
        format!(
            "{SCHEMA}\nprofiles\tHealthy\tT1DM\narms\tcontrol\tsource-event\nwindow-minute\t{window}\n"
        )
    }

    #[test]
    fn factorial_window_request_accepts_only_the_named_arms_and_canonical_minutes() {
        let w = Window::parse(document("12\t180").as_bytes()).unwrap();
        assert_eq!((w.start(), w.end(), w.samples()), (12, 180, 169));
        for row in [
            "180\t12", "12\t12", "0\t301", "01\t2", "1\t+2", "1\t2\tx", "1\t2\n",
        ] {
            assert!(Window::parse(document(row).as_bytes()).is_none());
        }
        let good = document("0\t300");
        for bad in [
            good.replace("T1DM", "arbitrary"),
            good.replace("source-event", "treatment"),
            good.replace('\n', "\r\n"),
            format!("{good}path\t/etc/example\n"),
        ] {
            assert!(Window::parse(bad.as_bytes()).is_none());
        }
    }
}
