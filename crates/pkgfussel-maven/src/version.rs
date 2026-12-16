//! Maven's versions and the ranges a dependency can name, compared the way Maven does.

use std::cmp::Ordering;

/// A version like `6.1.2`, `2.0.0-M1`, `5.3.1.RELEASE` or `1.0-SNAPSHOT`.
#[derive(Clone, Debug)]
pub struct Version {
    pub text: String,
    items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Item {
    Number(u64),
    Word(String),
}

/// Where a qualifier sorts: below the release are alpha, beta, milestone, rc and snapshot.
const RELEASE: u8 = 5;

fn rank(word: &str) -> u8 {
    match word {
        "alpha" | "a" => 0,
        "beta" | "b" => 1,
        "milestone" | "m" => 2,
        "rc" | "cr" => 3,
        "snapshot" => 4,
        "" | "ga" | "final" | "release" => RELEASE,
        "sp" => 6,
        _ => 7,
    }
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || !text.chars().all(|c| c.is_ascii_alphanumeric() || ".-_+".contains(c)) {
            return None;
        }
        let mut items = Vec::new();
        let lower = text.to_ascii_lowercase();
        for part in lower.split(['.', '-', '_']) {
            // `M1` and `RC2` are a word and a number.
            let mut rest = part;
            while !rest.is_empty() {
                let digits = rest.chars().take_while(char::is_ascii_digit).count();
                if digits > 0 {
                    items.push(Item::Number(rest[..digits].parse().ok()?));
                    rest = &rest[digits..];
                } else {
                    let letters = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
                    items.push(Item::Word(rest[..letters].to_owned()));
                    rest = &rest[letters..];
                }
            }
        }
        if !items.iter().any(|i| matches!(i, Item::Number(_))) {
            return None;
        }
        Some(Self { text: text.to_owned(), items })
    }

    /// Below a release: alpha, beta, milestone, release candidate or snapshot.
    pub fn is_prerelease(&self) -> bool {
        self.items.iter().any(|i| matches!(i, Item::Word(w) if rank(w) < RELEASE))
    }

    /// A trailing word that is no pre-release, like `jre` or `android`: parallel lines of one artifact.
    pub fn flavor(&self) -> Option<&str> {
        match self.items.last() {
            Some(Item::Word(w)) if rank(w) > RELEASE && w != "sp" => Some(w),
            _ => None,
        }
    }

    /// Major, minor and patch: the leading numbers.
    pub fn parts(&self) -> [u64; 3] {
        let mut out = [0; 3];
        for (slot, item) in out.iter_mut().zip(self.items.iter().take_while(|i| matches!(i, Item::Number(_)))) {
            if let Item::Number(n) = item {
                *slot = *n;
            }
        }
        out
    }
}

fn compare(a: Option<&Item>, b: Option<&Item>) -> Ordering {
    match (a, b) {
        (Some(Item::Number(x)), Some(Item::Number(y))) => x.cmp(y),
        (Some(Item::Number(_)), Some(Item::Word(_))) => Ordering::Greater,
        (Some(Item::Word(_)), Some(Item::Number(_))) => Ordering::Less,
        (Some(Item::Word(x)), Some(Item::Word(y))) => rank(x).cmp(&rank(y)).then_with(|| x.cmp(y)),
        (Some(Item::Number(x)), None) => x.cmp(&0),
        (None, Some(Item::Number(y))) => 0.cmp(y),
        (Some(Item::Word(x)), None) => rank(x).cmp(&RELEASE),
        (None, Some(Item::Word(y))) => RELEASE.cmp(&rank(y)),
        (None, None) => Ordering::Equal,
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let len = self.items.len().max(other.items.len());
        (0..len).map(|i| compare(self.items.get(i), other.items.get(i))).find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// What a dependency asks for: a plain version, which Maven takes as it is, or ranges.
#[derive(Clone, Debug)]
pub enum Requirement {
    Soft(Version),
    Ranges(Vec<Interval>),
}

#[derive(Clone, Debug)]
pub struct Interval {
    pub lower: Option<(Version, bool)>,
    pub upper: Option<(Version, bool)>,
}

impl Interval {
    fn contains(&self, v: &Version) -> bool {
        let above = self.lower.as_ref().is_none_or(|(l, inclusive)| if *inclusive { v >= l } else { v > l });
        let below = self.upper.as_ref().is_none_or(|(u, inclusive)| if *inclusive { v <= u } else { v < u });
        above && below
    }
}

impl Requirement {
    /// `1.2.3`, `[1.0]`, `[1.0,2.0)`, `(,1.0],[1.2,)`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if !text.starts_with(['[', '(']) {
            return Version::parse(text).map(Self::Soft);
        }
        let mut out = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            rest = rest.trim_start_matches([',', ' ']);
            if rest.is_empty() {
                break;
            }
            let open = rest.chars().next()?;
            let end = rest.find([']', ')'])?;
            let close = rest[end..].chars().next()?;
            let inner = &rest[1..end];
            rest = &rest[end + 1..];
            let bound = |s: &str, inclusive: bool| -> Option<Option<(Version, bool)>> {
                let s = s.trim();
                if s.is_empty() { Some(None) } else { Version::parse(s).map(|v| Some((v, inclusive))) }
            };
            let interval = match inner.split_once(',') {
                Some((l, u)) => Interval { lower: bound(l, open == '[')?, upper: bound(u, close == ']')? },
                None => {
                    let v = Version::parse(inner)?;
                    Interval { lower: Some((v.clone(), true)), upper: Some((v, true)) }
                }
            };
            out.push(interval);
        }
        (!out.is_empty()).then_some(Self::Ranges(out))
    }

    pub fn matches(&self, v: &Version) -> bool {
        match self {
            Self::Soft(soft) => soft == v,
            Self::Ranges(list) => list.iter().any(|i| i.contains(v)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn order_like_maven() {
        let sorted = [
            "1.0-alpha1",
            "1.0-beta2",
            "1.0-M1",
            "1.0-RC1",
            "1.0-SNAPSHOT",
            "1.0",
            "1.0-sp1",
            "1.0.1",
            "1.1",
            "2.0.0-M3",
            "2.0",
        ];
        for pair in sorted.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(v("1.0"), v("1.0.0"));
        assert_eq!(v("5.3.1.RELEASE"), v("5.3.1"));
        assert!(
            v("2.0.0-M1").is_prerelease() && v("1.0-SNAPSHOT").is_prerelease() && !v("5.3.1.RELEASE").is_prerelease()
        );
        assert_eq!(v("6.1.2").parts(), [6, 1, 2]);
        assert_eq!(
            (v("33.0.0-jre").flavor(), v("5.3.1.RELEASE").flavor(), v("1.0-M1").flavor()),
            (Some("jre"), None, None)
        );
        assert!(Version::parse("${spring.version}").is_none());
    }

    #[test]
    fn ranges() {
        let r = Requirement::parse("[1.0,2.0)").unwrap();
        assert!(r.matches(&v("1.0")) && r.matches(&v("1.9.9")) && !r.matches(&v("2.0")));
        let r = Requirement::parse("(,1.0],[1.2,)").unwrap();
        assert!(r.matches(&v("0.9")) && !r.matches(&v("1.1")) && r.matches(&v("3")));
        assert!(Requirement::parse("[1.5]").unwrap().matches(&v("1.5.0")));
        assert!(matches!(Requirement::parse("1.2.3"), Some(Requirement::Soft(_))));
    }
}
