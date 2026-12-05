#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ByteToLine {
    /// Byte offset of the start of each line (1-indexed line number = index + 1).
    line_starts: Vec<u32>,
}

impl ByteToLine {
    /// The table after bytes `start..old_end` of the source were replaced
    /// by `new_mid`: lines before `start` stay, lines after `old_end`
    /// shift, and only `new_mid` is scanned.
    pub fn splice(&mut self, start: usize, old_end: usize, new_mid: &str) {
        let starts = &mut self.line_starts;
        // Starts made by a '\n' in `start..old_end` are in (start, old_end].
        let lo = starts.partition_point(|&s| (s as usize) <= start);
        let hi = starts.partition_point(|&s| (s as usize) <= old_end);
        let delta = new_mid.len() as i64 - (old_end - start) as i64;
        if delta != 0 {
            for s in &mut starts[hi..] {
                *s = (*s as i64 + delta) as u32;
            }
        }
        let added = new_mid
            .bytes()
            .enumerate()
            .filter(|&(_, b)| b == b'\n')
            .map(|(i, _)| (start + i + 1) as u32);
        starts.splice(lo..hi, added);
    }

    /// Byte offset where 1-based `line` starts, or `None` if out of range.
    pub fn line_start(&self, line: u32) -> Option<usize> {
        line.checked_sub(1)
            .and_then(|i| self.line_starts.get(i as usize))
            .map(|&b| b as usize)
    }

    /// 1-indexed line number for a byte offset. Returns the last line if `byte`
    /// is past the end. Empty source returns 1.
    pub fn line_for_byte(&self, byte: usize) -> u32 {
        if self.line_starts.is_empty() {
            return 1;
        }
        let byte = byte as u32;
        match self.line_starts.binary_search(&byte) {
            Ok(i) => (i as u32) + 1,
            Err(0) => 1,
            Err(i) => i as u32,
        }
    }
}

pub fn build_byte_to_line(src: &str) -> ByteToLine {
    let mut starts = vec![0u32];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            starts.push((i + 1) as u32);
        }
    }
    ByteToLine {
        line_starts: starts,
    }
}

/// Largest index `i` such that `block_lines[i] <= line`. Returns `Some(0)` if
/// `line` precedes the first block (clamp). Returns `None` only if the slice is
/// empty.
pub fn block_for_line(line: u32, block_lines: &[u32]) -> Option<usize> {
    if block_lines.is_empty() {
        return None;
    }
    match block_lines.binary_search(&line) {
        Ok(i) => Some(i),
        Err(0) => Some(0),
        Err(i) => Some(i - 1),
    }
}

#[cfg(test)]
mod splice_tests {
    use super::*;

    #[test]
    fn splice_matches_a_full_build() {
        let cases = [
            ("a\nb\nc\n", 2, 3, "x"),
            ("a\nb\nc\n", 1, 2, ""),
            ("a\nb\nc\n", 1, 1, "\n\n"),
            ("a\nb\nc\n", 0, 6, "z"),
            ("", 0, 0, "q\n"),
            ("abc", 3, 3, "\n"),
            ("one\n\ntwo\n", 4, 5, "mid\n\n"),
        ];
        for (old, start, old_end, mid) in cases {
            let new = format!("{}{mid}{}", &old[..start], &old[old_end..]);
            let mut t = build_byte_to_line(old);
            t.splice(start, old_end, mid);
            assert_eq!(
                t,
                build_byte_to_line(&new),
                "{old:?} {start}..{old_end} {mid:?}"
            );
        }
    }
}
