pub fn offset_to_line_char(text: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let before = &text[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let ch = match before.rfind('\n') {
        Some(nl) => offset - nl - 1,
        None => offset,
    };
    (line, ch)
}

pub fn line_char_to_offset(text: &str, line: usize, ch: usize) -> usize {
    let mut offset = 0usize;
    for (i, l) in text.split('\n').enumerate() {
        if i >= line {
            break;
        }
        offset += l.len() + 1; // +1 for newline
    }
    offset + ch
}

pub fn from_lexer(line1: u32, col1: u32) -> (u32, u32) {
    (line1.saturating_sub(1), col1.saturating_sub(1))
}
