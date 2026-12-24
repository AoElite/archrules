//! Paths and patterns (SPEC sections 1 and 2).

/// A path: a non-empty list of non-empty segments.
pub type Path = Vec<String>;

/// Splits `text` at `separator` into a path or raw pattern.
pub fn split(text: &str, separator: &str) -> Vec<String> {
    text.split(separator).map(str::to_owned).collect()
}

/// Prints a path or raw pattern with `separator`.
pub fn join(segments: &[String], separator: &str) -> String {
    segments.join(separator)
}

/// Prints a path or raw pattern in a path format (SPEC section 3): joined with `separator`,
/// where a segment after the first that starts with one of `attached` has no separator
/// before it, and the first segment loses the first of `hidden` that it starts with.
pub(crate) fn print_path(
    segments: &[String],
    separator: &str,
    attached: &[String],
    hidden: &[String],
) -> String {
    let mut text = String::new();
    for (index, segment) in segments.iter().enumerate() {
        if index == 0 {
            let shown = hidden
                .iter()
                .find_map(|prefix| segment.strip_prefix(prefix.as_str()));
            text.push_str(shown.unwrap_or(segment));
        } else {
            if !attached
                .iter()
                .any(|prefix| segment.starts_with(prefix.as_str()))
            {
                text.push_str(separator);
            }
            text.push_str(segment);
        }
    }
    text
}

/// True when `prefix` is a prefix of `path`. A path is a prefix of itself.
pub fn is_prefix(prefix: &[String], path: &[String]) -> bool {
    prefix.len() <= path.len() && prefix.iter().zip(path).all(|(a, b)| a == b)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    /// `**`: zero or more whole segments.
    Any,
    /// A literal segment with no `*`.
    Literal(String),
    /// `*`: any single segment.
    Star,
    /// `prefix*` with no other `*`.
    Prefix(String),
    /// `*suffix` with no other `*`.
    Suffix(String),
    /// A glob for one segment. `*` matches any run of characters.
    Glob(String),
}

impl Segment {
    fn from_raw(raw: &str) -> Segment {
        match raw.find('*') {
            None => Segment::Literal(raw.to_owned()),
            Some(_) if raw == "*" => Segment::Star,
            Some(pos) if pos == raw.len() - 1 => Segment::Prefix(raw[..pos].to_owned()),
            Some(0) if !raw[1..].contains('*') => Segment::Suffix(raw[1..].to_owned()),
            Some(_) => Segment::Glob(raw.to_owned()),
        }
    }

    fn matches(&self, text: &str) -> bool {
        match self {
            Segment::Literal(literal) => text == literal,
            Segment::Star => true,
            Segment::Prefix(prefix) => text.starts_with(prefix.as_str()),
            Segment::Suffix(suffix) => text.ends_with(suffix.as_str()),
            Segment::Glob(glob) => glob_matches(glob.as_bytes(), text.as_bytes()),
            Segment::Any => unreachable!("`**` matches whole segments"),
        }
    }
}

/// A validated pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    segments: Vec<Segment>,
    /// True when at least one segment is `**`.
    has_any: bool,
    /// True when all non-`**` segments come before any `**` (no `**` followed by another segment).
    prefix_only: bool,
    /// Number of non-`**` segments, a lower bound on matching path length.
    min_len: usize,
}

impl Pattern {
    /// Validates raw segments. Returns `None` when the pattern is invalid.
    pub fn new(raw: &[String]) -> Option<Pattern> {
        if raw.is_empty() {
            return None;
        }
        let mut segments = Vec::with_capacity(raw.len());
        let mut has_any = false;
        let mut prefix_only = true;
        let mut min_len = 0;
        for segment in raw {
            if segment.is_empty() {
                return None;
            }
            if segment == "**" {
                has_any = true;
                segments.push(Segment::Any);
            } else if segment.contains("**") {
                return None;
            } else {
                if has_any {
                    prefix_only = false;
                }
                min_len += 1;
                segments.push(Segment::from_raw(segment));
            }
        }
        Some(Pattern {
            segments,
            has_any,
            prefix_only,
            min_len,
        })
    }

    /// Exact match: the pattern matches the whole path.
    pub fn matches(&self, path: &[String]) -> bool {
        if self.prefix_only {
            return (self.has_any || path.len() == self.min_len)
                && path.len() >= self.min_len
                && self.segments[..self.min_len]
                    .iter()
                    .zip(path)
                    .all(|(segment, text)| segment.matches(text));
        }
        if path.len() < self.min_len {
            return false;
        }
        matches_from(&self.segments, path)
    }

    /// Match within: the pattern matches some non-empty prefix of the path.
    pub fn matches_within(&self, path: &[String]) -> bool {
        if path.len() < self.min_len || path.is_empty() {
            return false;
        }
        if self.prefix_only {
            return self.segments[..self.min_len]
                .iter()
                .zip(path)
                .all(|(segment, text)| segment.matches(text));
        }
        matches_prefix(&self.segments, path, false)
    }

    /// The first segment, when it has no wildcard.
    pub fn literal_head(&self) -> Option<&str> {
        match self.segments.first() {
            Some(Segment::Literal(literal)) => Some(literal),
            _ => None,
        }
    }

    /// The number of pattern segments.
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Always false. A valid pattern has at least one segment.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// True when the pattern starts with the segments of `path` and these have no wildcard.
    pub fn literal_prefix_is(&self, path: &[String]) -> bool {
        path.len() <= self.segments.len()
            && self
                .segments
                .iter()
                .zip(path)
                .all(|(segment, wanted)| matches!(segment, Segment::Literal(lit) if lit == wanted))
    }
}

fn skip_any(mut pattern: &[Segment]) -> &[Segment] {
    while let Some((Segment::Any, rest)) = pattern.split_first() {
        pattern = rest;
    }
    pattern
}

fn matches_from(pattern: &[Segment], path: &[String]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((Segment::Any, rest)) => {
            let rest = skip_any(rest);
            if rest.is_empty() {
                return true;
            }
            (0..=path.len()).any(|skip| matches_from(rest, &path[skip..]))
        }
        Some((segment, rest)) => match path.split_first() {
            Some((head, tail)) => segment.matches(head) && matches_from(rest, tail),
            None => false,
        },
    }
}

fn matches_prefix(pattern: &[Segment], path: &[String], consumed: bool) -> bool {
    match pattern.split_first() {
        None => consumed,
        Some((Segment::Any, rest)) => {
            let rest = skip_any(rest);
            if rest.is_empty() {
                return consumed || !path.is_empty();
            }
            (0..=path.len()).any(|skip| matches_prefix(rest, &path[skip..], consumed || skip > 0))
        }
        Some((segment, rest)) => match path.split_first() {
            Some((head, tail)) => segment.matches(head) && matches_prefix(rest, tail, true),
            None => false,
        },
    }
}

/// Matches one segment against a glob in which `*` is any run of characters.
///
/// The match is on the bytes of the texts. That gives the same answer as a match on
/// characters: `*` is one byte, and in UTF-8 a character cannot begin inside another one.
fn glob_matches(glob: &[u8], text: &[u8]) -> bool {
    if !glob.contains(&b'*') {
        return glob == text;
    }
    let (mut g, mut t) = (0, 0);
    let mut backtrack: Option<(usize, usize)> = None;
    while t < text.len() {
        if g < glob.len() && glob[g] == b'*' {
            backtrack = Some((g, t));
            g += 1;
        } else if g < glob.len() && glob[g] == text[t] {
            g += 1;
            t += 1;
        } else if let Some((star, start)) = backtrack {
            backtrack = Some((star, start + 1));
            g = star + 1;
            t = start + 1;
        } else {
            return false;
        }
    }
    glob[g..].iter().all(|c| *c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(text: &str) -> Pattern {
        Pattern::new(&split(text, "::")).expect("valid pattern")
    }

    fn path(text: &str) -> Path {
        split(text, "::")
    }

    #[test]
    fn globs_stay_inside_one_segment() {
        assert!(glob_matches(b"*", b"abc"));
        assert!(glob_matches(b"a*c", b"abc"));
        assert!(glob_matches(b"a*c", b"ac"));
        assert!(glob_matches(b"*_pass", b"inline_pass"));
        assert!(glob_matches(b"a*b*c", b"aXbYbZc"));
        assert!(!glob_matches(b"a*c", b"abd"));
        assert!(!glob_matches(b"abc", b"abcd"));
        assert!(!pattern("crate::*").matches(&path("crate::a::b")));
    }

    #[test]
    fn globs_match_text_that_is_not_ascii() {
        assert!(pattern("crate::grüße").matches(&path("crate::grüße")));
        assert!(!pattern("crate::grüße").matches(&path("crate::grüsse")));
        assert!(pattern("crate::*ße").matches(&path("crate::grüße")));
        assert!(pattern("crate::gr*e").matches(&path("crate::grüße")));
        assert!(pattern("crate::日*語").matches(&path("crate::日本語")));
        assert!(!pattern("crate::日*語").matches(&path("crate::日本")));
        // `é` and `è` have the same first byte. A star must not match a part of a character.
        assert!(!pattern("crate::*è").matches(&path("crate::é")));
    }

    #[test]
    fn double_star_is_zero_or_more_segments() {
        let p = pattern("crate::a::**");
        assert!(p.matches(&path("crate::a")));
        assert!(p.matches(&path("crate::a::b::c")));
        assert!(!p.matches(&path("crate::ab")));
        assert!(pattern("**::tests").matches(&path("crate::x::tests")));
        assert!(pattern("**").matches(&path("x")));
    }

    #[test]
    fn within_matches_a_prefix() {
        assert!(pattern("std::fs").matches_within(&path("std::fs::read")));
        assert!(pattern("std::fs").matches_within(&path("std::fs")));
        assert!(!pattern("std::fs").matches_within(&path("std")));
        assert!(!pattern("std::fs").matches_within(&path("std::fsx::read")));
        assert!(!pattern("**").matches_within(&[]));
        assert!(pattern("**").matches_within(&path("a")));
        assert!(pattern("**::**").matches_within(&path("a::b")));
        assert!(pattern("src::util::**").matches_within(&path("src::util::a::b")));
        assert!(!pattern("src::util::**").matches_within(&path("src::api::a::b")));
        assert!(pattern("src::**::db").matches_within(&path("src::x::db::item")));
        assert!(pattern("src::**::db").matches_within(&path("src::db::item")));
        assert!(!pattern("src::**::db").matches_within(&path("src::x::api")));
        assert!(pattern("a::pre*::*suf::*").matches_within(&path("a::prefix::xsuf::y::z")));
        assert!(!pattern("a::pre*::*suf::*").matches_within(&path("a::other::xsuf::y")));
    }

    #[test]
    fn invalid_patterns_are_rejected() {
        assert!(Pattern::new(&[]).is_none());
        assert!(Pattern::new(&split("a::::b", "::")).is_none());
        assert!(Pattern::new(&split("a::b**", "::")).is_none());
        assert!(Pattern::new(&split("", "::")).is_none());
    }

    #[test]
    fn fast_paths_match_general_matcher() {
        let pat_tokens = [
            "a", "b", "foo", "bar", "*", "**", "a*", "*b", "a*b", "f*o*o", "gr*ße",
        ];
        let seg_tokens = [
            "a", "b", "ab", "axb", "foo", "fooo", "bar", "grüße", "grüsse",
        ];
        let mut state: u64 = 0xA5A5_1234_5678_9ABC;
        let mut next = |below: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % below
        };
        for _ in 0..200 {
            let pat_len = 1 + next(4);
            let raw: Vec<String> = (0..pat_len)
                .map(|_| pat_tokens[next(pat_tokens.len())].to_owned())
                .collect();
            let compiled = Pattern::new(&raw).expect("valid pattern");
            for _ in 0..10 {
                let path_len = 1 + next(5);
                let sample: Vec<String> = (0..path_len)
                    .map(|_| seg_tokens[next(seg_tokens.len())].to_owned())
                    .collect();
                assert_eq!(
                    compiled.matches(&sample),
                    matches_from(&compiled.segments, &sample),
                    "exact mismatch for {raw:?} vs {sample:?}"
                );
                assert_eq!(
                    compiled.matches_within(&sample),
                    matches_prefix(&compiled.segments, &sample, false),
                    "within mismatch for {raw:?} vs {sample:?}"
                );
            }
        }
    }
}

/// Run with `cargo kani -p archrules-core`: see docs/development.md.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// The most bytes in the glob and in the text.
    const MAX: usize = 5;

    /// Up to `MAX` bytes. The loops of the proof run to `MAX` and not to `length`: with a
    /// bound that is known, the solver needs seconds and not minutes.
    struct Text {
        bytes: [u8; MAX],
        length: usize,
    }

    impl Text {
        fn any() -> Text {
            let text = Text {
                bytes: kani::any(),
                length: kani::any_where(|length| *length <= MAX),
            };
            kani::assume(text.has_whole_characters());
            text
        }

        fn as_bytes(&self) -> &[u8] {
            &self.bytes[..self.length]
        }

        /// True for all UTF-8, and for some bytes that only have its form.
        fn has_whole_characters(&self) -> bool {
            let mut whole = true;
            let mut missing = 0;
            for at in 0..MAX {
                if at < self.length {
                    let ones = self.bytes[at].leading_ones();
                    if missing > 0 {
                        whole &= ones == 1;
                        missing -= 1;
                    } else {
                        whole &= ones == 0 || (2..=4).contains(&ones);
                        missing = ones.saturating_sub(1);
                    }
                }
            }
            whole && missing == 0
        }

        /// Bit `n` is set when `test` holds for the byte at `n`.
        fn bits(&self, test: impl Fn(u8) -> bool) -> u8 {
            let mut bits = 0;
            for at in 0..MAX {
                bits |= u8::from(at < self.length && test(self.bytes[at])) << at;
            }
            bits
        }
    }

    /// What a glob means (SPEC section 2): `*` takes any run of whole characters, and every
    /// other character takes itself. Bit `n` of `ends` is set when the glob up to here can
    /// take the first `n` bytes of the text.
    fn meaning(glob: &Text, text: &Text) -> bool {
        let end = 1 << text.length;
        let boundaries = end | text.bits(|byte| byte.leading_ones() != 1);
        let mut ends = 1;
        for at in 0..MAX {
            if at < glob.length {
                let wanted = glob.bytes[at];
                if wanted == b'*' {
                    for _ in 0..MAX {
                        ends |= ends << 1;
                    }
                    ends &= boundaries;
                } else {
                    ends = (ends & text.bits(|byte| byte == wanted)) << 1;
                }
            }
        }
        ends & end != 0
    }

    #[kani::proof]
    #[kani::unwind(22)]
    fn a_glob_matches_what_the_specification_says() {
        let (glob, text) = (Text::any(), Text::any());
        assert!(glob_matches(glob.as_bytes(), text.as_bytes()) == meaning(&glob, &text));
    }
}
