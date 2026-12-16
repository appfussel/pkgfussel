//! Composer's versions and constraints. They differ from semver: up to four numbers, stabilities
//! like `beta2` or `RC1`, `~1.2` up to below 2.0, wildcards like `1.2.*`, `|` for "or" and `,`
//! or a space for "and".

use std::cmp::Ordering;

/// How finished a release is, lowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stability {
    Dev,
    Alpha,
    Beta,
    Rc,
    Stable,
    /// `-p1` and the like: a fix after a release.
    Patch,
}

impl Stability {
    /// As composer.json writes it: `dev`, `alpha`, `beta`, `RC` or `stable`.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dev" => Some(Self::Dev),
            "alpha" => Some(Self::Alpha),
            "beta" => Some(Self::Beta),
            "rc" => Some(Self::Rc),
            "stable" => Some(Self::Stable),
            _ => None,
        }
    }

    /// The lowest stability a constraint asks for: a flag like `@beta`, or a pre-release it names
    /// like `^2.0.0-RC1`. `None` when it asks for none.
    pub fn of_constraint(constraint: &str) -> Option<Self> {
        constraint
            .split(['|', ',', ' '])
            .filter(|w| !w.is_empty())
            .filter_map(|word| {
                let (version, flag) = word.split_once('@').map_or((word, None), |(v, f)| (v, Some(f)));
                let flag = flag.and_then(Self::parse);
                let named = Version::parse(version.trim_start_matches(['^', '~', '>', '<', '=', '!']))
                    .map(|v| v.stability)
                    .filter(|s| *s < Self::Stable);
                flag.into_iter().chain(named).min()
            })
            .min()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub parts: [u64; 4],
    pub stability: Stability,
    pub number: u64,
}

impl Version {
    /// `1.2.3`, `v6.4.1`, `1.0.0-beta2`, `2.0.0-RC1`, `1.2.3.4`; not a branch like `dev-main`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let numbers_end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
        let (numbers, rest) = text.split_at(numbers_end);
        let numbers = numbers.trim_end_matches('.');
        let mut parts = [0u64; 4];
        let mut count = 0;
        for (i, piece) in numbers.split('.').enumerate() {
            if i >= 4 {
                return None;
            }
            parts[i] = piece.parse().ok()?;
            count += 1;
        }
        if count == 0 {
            return None;
        }
        let (stability, number) = suffix(rest)?;
        Some(Self { parts, stability, number })
    }

    pub fn is_stable(&self) -> bool {
        self.stability >= Stability::Stable
    }

    /// Major, minor and patch, for the update kind.
    pub fn three(&self) -> [u64; 3] {
        [self.parts[0], self.parts[1], self.parts[2]]
    }

    fn lowest(parts: [u64; 4]) -> Self {
        Self { parts, stability: Stability::Dev, number: 0 }
    }
}

fn suffix(rest: &str) -> Option<(Stability, u64)> {
    let rest = rest.trim_start_matches(['-', '_', '.', '+']).to_ascii_lowercase();
    let rest = rest.strip_suffix("-dev").map(str::to_owned).unwrap_or(rest);
    if rest.is_empty() {
        return Some((Stability::Stable, 0));
    }
    let letters_end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
    let (word, digits) = rest.split_at(letters_end);
    let stability = match word {
        "dev" => Stability::Dev,
        "alpha" | "a" => Stability::Alpha,
        "beta" | "b" => Stability::Beta,
        "rc" => Stability::Rc,
        "stable" => Stability::Stable,
        "patch" | "pl" | "p" => Stability::Patch,
        _ => return None,
    };
    let digits = digits.trim_start_matches(['.', '-']);
    let number = if digits.is_empty() { 0 } else { digits.split('.').next()?.parse().ok()? };
    Some((stability, number))
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts.cmp(&other.parts).then(self.stability.cmp(&other.stability)).then(self.number.cmp(&other.number))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Ge,
    Gt,
    Le,
    Lt,
    Eq,
    Ne,
}

/// A constraint: any of several sets of bounds, each to be met in full.
#[derive(Clone, Debug)]
pub struct Constraint {
    any: Vec<Vec<(Op, Version)>>,
}

impl Constraint {
    /// `None` for a branch (`dev-main`) and for what cannot be read.
    pub fn parse(text: &str) -> Option<Self> {
        let mut any = Vec::new();
        for alternative in text.split("||").flat_map(|s| s.split('|')) {
            let alternative = alternative.trim();
            if alternative.is_empty() {
                return None;
            }
            any.push(all_of(alternative)?);
        }
        (!any.is_empty()).then_some(Self { any })
    }

    pub fn matches(&self, v: &Version) -> bool {
        self.any.iter().any(|all| {
            all.iter().all(|(op, bound)| match op {
                Op::Ge => v >= bound,
                Op::Gt => v > bound,
                Op::Le => v <= bound,
                Op::Lt => v < bound,
                Op::Eq => v == bound,
                Op::Ne => v != bound,
            })
        })
    }
}

fn all_of(text: &str) -> Option<Vec<(Op, Version)>> {
    // `1.0 - 2.0`: from the first, up to and with the second.
    let words: Vec<&str> = text.split([',', ' ']).filter(|w| !w.is_empty()).collect();
    if let [from, "-", to] = words.as_slice() {
        let from = Version::lowest(partial(from)?.0);
        let (to_parts, count) = partial(to)?;
        // A partial upper end takes everything it starts: `- 2.1` goes up to below 2.2.
        return Some(if count < 4 && count > 0 {
            vec![(Op::Ge, from), (Op::Lt, Version::lowest(bump(to_parts, count - 1)))]
        } else {
            vec![(Op::Ge, from), (Op::Le, Version::parse(to)?)]
        });
    }
    let mut out = Vec::new();
    // `>= 1.2` may come with a space after the operator.
    let mut pending: Option<&str> = None;
    for word in words {
        let word = match pending.take() {
            Some(op) => format!("{op}{word}"),
            None if matches!(word, ">=" | "<=" | ">" | "<" | "=" | "==" | "!=" | "<>" | "^" | "~") => {
                pending = Some(word);
                continue;
            }
            None => word.to_owned(),
        };
        out.extend(one(&word)?);
    }
    (pending.is_none() && !out.is_empty()).then_some(out)
}

/// Numbers of a partial version and how many there are; `*` and `x` stop it.
fn partial(text: &str) -> Option<([u64; 4], usize)> {
    let text = text.split('@').next()?.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let mut parts = [0u64; 4];
    let mut count = 0;
    for piece in text.split('.') {
        if matches!(piece, "*" | "x" | "X") {
            break;
        }
        let digits_end = piece.find(|c: char| !c.is_ascii_digit()).unwrap_or(piece.len());
        if digits_end == 0 || count >= 4 {
            return None;
        }
        parts[count] = piece[..digits_end].parse().ok()?;
        count += 1;
        if digits_end < piece.len() {
            break;
        }
    }
    (count > 0).then_some((parts, count))
}

/// `parts` with the part at `at` one up and the ones after it 0.
fn bump(mut parts: [u64; 4], at: usize) -> [u64; 4] {
    parts[at] += 1;
    for p in parts.iter_mut().skip(at + 1) {
        *p = 0;
    }
    parts
}

/// The lower end of `^` and `~`: a release takes its pre-releases in, a pre-release starts at itself.
fn from_of(text: &str, parts: [u64; 4]) -> Version {
    match Version::parse(text) {
        Some(v) if !v.is_stable() => v,
        _ => Version::lowest(parts),
    }
}

fn one(word: &str) -> Option<Vec<(Op, Version)>> {
    // The stability flag (`@dev`, `@beta`) only widens what may be installed.
    let word = word.split('@').next()?.trim();
    if word.is_empty() || word == "*" {
        return Some(vec![(Op::Ge, Version::lowest([0; 4]))]);
    }
    if word.starts_with("dev-") || word.ends_with("-dev") && !word.contains('.') {
        return None;
    }
    let full = |text: &str| Version::parse(text).or_else(|| partial(text).map(|(p, _)| Version::lowest(p)));
    let bounds =
        |from: [u64; 4], below: [u64; 4]| vec![(Op::Ge, Version::lowest(from)), (Op::Lt, Version::lowest(below))];
    if let Some(rest) = word.strip_prefix('^') {
        let (parts, count) = partial(rest)?;
        // Up to the next change of the first part that is not 0, or of the last part given.
        let at = parts[..count.min(3)].iter().position(|&n| n != 0).unwrap_or(count.min(3) - 1);
        return Some(vec![(Op::Ge, from_of(rest, parts)), (Op::Lt, Version::lowest(bump(parts, at)))]);
    }
    if let Some(rest) = word.strip_prefix('~') {
        let (parts, count) = partial(rest)?;
        // `~1.2` up to below 2.0, `~1.2.3` up to below 1.3: the part before the last given goes up.
        let at = count.saturating_sub(2);
        return Some(vec![(Op::Ge, from_of(rest, parts)), (Op::Lt, Version::lowest(bump(parts, at)))]);
    }
    if word.contains(['*', 'x', 'X']) && !word.starts_with(['<', '>', '=', '!']) {
        let (parts, count) = partial(word)?;
        return Some(if count == 0 { vec![] } else { bounds(parts, bump(parts, count - 1)) });
    }
    let (op, rest) = [
        (">=", Op::Ge),
        ("<=", Op::Le),
        ("<>", Op::Ne),
        ("!=", Op::Ne),
        ("==", Op::Eq),
        (">", Op::Gt),
        ("<", Op::Lt),
        ("=", Op::Eq),
    ]
    .iter()
    .find_map(|(text, op)| word.strip_prefix(text).map(|rest| (*op, rest)))
    .unwrap_or((Op::Eq, word));
    let version = full(rest.trim())?;
    // `<2.0` means below the first build of 2.0, its pre-releases too.
    let version = match op {
        Op::Lt | Op::Ge if version.is_stable() && version.number == 0 => Version::lowest(version.parts),
        _ => version,
    };
    Some(vec![(op, version)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn allows(constraint: &str, version: &str) -> bool {
        Constraint::parse(constraint).unwrap().matches(&v(version))
    }

    #[test]
    fn versions() {
        assert!(v("v6.4.1") > v("6.4.0"));
        assert!(v("1.0.0-beta2") > v("1.0.0-beta1"));
        assert!(v("1.0.0-RC1") > v("1.0.0-beta9"));
        assert!(v("1.0.0") > v("1.0.0-RC1"));
        assert!(v("1.2.3.4") > v("1.2.3"));
        assert!(v("1.0.0-p1") > v("1.0.0"));
        assert!(!v("2.0.0-alpha1").is_stable());
        assert!(Version::parse("dev-main").is_none());
    }

    #[test]
    fn stability_flags() {
        assert_eq!(Stability::of_constraint("^2.0@beta"), Some(Stability::Beta));
        assert_eq!(Stability::of_constraint("^2.0.0-RC1"), Some(Stability::Rc));
        assert_eq!(Stability::of_constraint("^1.0 || ^2.0@dev"), Some(Stability::Dev));
        assert_eq!(Stability::of_constraint("^2.0"), None);
        assert_eq!(Stability::of_constraint("*@stable"), Some(Stability::Stable));
    }

    #[test]
    fn constraints() {
        assert!(allows("^1.2", "1.9.0") && !allows("^1.2", "2.0.0") && !allows("^1.2", "1.1.9"));
        assert!(allows("^0.3", "0.3.9") && !allows("^0.3", "0.4.0"));
        assert!(allows("^0.0.3", "0.0.3") && !allows("^0.0.3", "0.0.4"));
        // Composer's tilde with two parts goes up to the next major.
        assert!(allows("~1.2", "1.9.0") && !allows("~1.2", "2.0.0"));
        assert!(allows("~1.2.3", "1.2.9") && !allows("~1.2.3", "1.3.0"));
        assert!(allows("1.2.*", "1.2.7") && !allows("1.2.*", "1.3.0"));
        assert!(allows("^7.4 || ^8.0", "8.3.1") && allows("^7.4|^8.0", "7.4.0") && !allows("^7.4 || ^8.0", "9.0.0"));
        assert!(allows(">=1.0 <2.0", "1.5.0") && allows(">=1.0, <2.0", "1.5.0") && !allows(">= 1.0 < 2.0", "2.0.0"));
        assert!(allows("1.0 - 2.1", "2.1.9") && !allows("1.0 - 2.1", "2.2.0"));
        assert!(allows("1.2.3", "v1.2.3") && !allows("1.2.3", "1.2.4"));
        assert!(allows("*", "0.1.0") && allows("^2.0@dev", "2.1.0"));
        assert!(!allows("<2.0", "2.0.0-beta1"));
        assert!(Constraint::parse("dev-main").is_none());
    }
}
