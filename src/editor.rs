#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    text: String,
    cursor: usize,
}

impl Draft {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn cursor_utf16(&self) -> usize {
        self.text
            .chars()
            .take(self.cursor)
            .map(char::len_utf16)
            .sum()
    }

    pub fn replace(&mut self, text: String) {
        self.cursor = text.chars().count();
        self.text = text;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    pub fn take(&mut self) -> String {
        let taken = std::mem::take(&mut self.text);
        self.cursor = 0;
        taken
    }

    pub fn insert(&mut self, insertion: &str) {
        let byte = self.byte_offset(self.cursor);
        self.text.insert_str(byte, insertion);
        self.cursor += insertion.chars().count();
    }

    pub fn backspace(&mut self) {
        if let Some(previous) = self.cursor.checked_sub(1) {
            let at = self.byte_offset(previous);
            self.text.remove(at);
            self.cursor = previous;
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.text.chars().count() {
            let at = self.byte_offset(self.cursor);
            self.text.remove(at);
        }
    }

    pub fn delete_word(&mut self) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut start = self.cursor;
        while start > 0 && chars[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        let from = self.byte_offset(start);
        let to = self.byte_offset(self.cursor);
        self.text.replace_range(from..to, "");
        self.cursor = start;
    }

    pub fn move_by(&mut self, delta: isize) {
        let length = self.text.chars().count();
        self.cursor = self.cursor.saturating_add_signed(delta).min(length);
    }

    pub fn move_to_line(&mut self, start: bool) {
        let chars: Vec<char> = self.text.chars().collect();
        let line_start = chars[..self.cursor]
            .iter()
            .rposition(|character| *character == '\n')
            .map_or(0, |index| index + 1);
        let line_end = chars[self.cursor..]
            .iter()
            .position(|character| *character == '\n')
            .map_or(chars.len(), |index| self.cursor + index);
        self.cursor = if start { line_start } else { line_end };
    }

    pub fn drop_before_cursor(&mut self) {
        self.text = self.text.chars().skip(self.cursor).collect();
        self.cursor = 0;
    }

    fn byte_offset(&self, chars: usize) -> usize {
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::Draft;

    #[test]
    fn cursor_and_edits_are_codepoint_based() {
        let mut draft = Draft::new();
        draft.insert("a😀b");
        assert_eq!(draft.cursor_utf16(), 4);
        draft.move_by(-1);
        draft.insert("界");
        assert_eq!(draft.text(), "a😀界b");
        draft.backspace();
        assert_eq!(draft.text(), "a😀b");
    }

    #[test]
    fn line_movement_uses_logical_lines() {
        let mut draft = Draft::new();
        draft.insert("one\ntwo");
        draft.move_to_line(true);
        assert_eq!(draft.cursor, 4);
        draft.move_to_line(false);
        assert_eq!(draft.cursor, 7);
    }
}
