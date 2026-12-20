//! Spelling, from macOS's spell checker (NSSpellChecker); nothing elsewhere.

use std::ops::Range;

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2_app_kit::NSSpellChecker;
    use objc2_foundation::{NSRange, NSString};

    fn checker() -> Retained<NSSpellChecker> {
        NSSpellChecker::sharedSpellChecker()
    }

    /// Misspelled words' UTF-16 ranges.
    pub fn check(text: &str) -> Vec<(usize, usize)> {
        let s = NSString::from_str(text);
        let len = s.length();
        let c = checker();
        let mut out = Vec::new();
        let mut at = 0;
        while at < len {
            let r = c.checkSpellingOfString_startingAt(&s, at as isize);
            // NSNotFound, or wrapped around to the start.
            if r.length == 0 || r.location >= len || r.location < at {
                break;
            }
            out.push((r.location, r.location + r.length));
            at = r.location + r.length;
        }
        out
    }

    pub fn guesses(word: &str) -> Vec<String> {
        let s = NSString::from_str(word);
        let r = NSRange::new(0, s.length());
        checker()
            .guessesForWordRange_inString_language_inSpellDocumentWithTag(r, &s, None, 0)
            .map(|a| a.iter().map(|g| g.to_string()).take(6).collect())
            .unwrap_or_default()
    }

    pub fn learn(word: &str) {
        checker().learnWord(&NSString::from_str(word));
    }

    pub fn ignore(word: &str) {
        checker().ignoreWord_inSpellDocumentWithTag(&NSString::from_str(word), 0);
    }
}

#[cfg(not(target_os = "macos"))]
mod mac {
    pub fn check(_: &str) -> Vec<(usize, usize)> {
        Vec::new()
    }
    pub fn guesses(_: &str) -> Vec<String> {
        Vec::new()
    }
    pub fn learn(_: &str) {}
    pub fn ignore(_: &str) {}
}

pub use mac::{guesses, ignore, learn};

/// The misspelled words of `text` (byte ranges), checking only the `prose` byte ranges.
pub fn misspelled(text: &str, prose: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for r in prose {
        let piece = &text[r.clone()];
        if !piece.chars().any(char::is_alphabetic) {
            continue;
        }
        // UTF-16 offsets back to bytes.
        let mut u16_to_byte = Vec::with_capacity(piece.len() + 1);
        for (i, c) in piece.char_indices() {
            for _ in 0..c.len_utf16() {
                u16_to_byte.push(i);
            }
        }
        u16_to_byte.push(piece.len());
        for (a, b) in mac::check(piece) {
            if let (Some(&a), Some(&b)) = (u16_to_byte.get(a), u16_to_byte.get(b)) {
                out.push(r.start + a..r.start + b);
            }
        }
    }
    out
}
