#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
}

const UNDO_LIMIT: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    text: String,
    cursor: usize,
    undo: Vec<Snapshot>,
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

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn cursor_utf16(&self) -> usize {
        char_to_utf16(&self.text, self.cursor)
    }

    pub fn utf16_len(&self) -> usize {
        self.text.chars().map(char::len_utf16).sum()
    }

    pub fn replace(&mut self, text: String) {
        self.record();
        self.cursor = text.chars().count();
        self.text = text;
    }

    pub fn clear(&mut self) {
        if self.text.is_empty() && self.cursor == 0 {
            return;
        }
        self.record();
        self.text.clear();
        self.cursor = 0;
    }

    pub fn take(&mut self) -> String {
        self.record();
        self.cursor = 0;
        std::mem::take(&mut self.text)
    }

    pub fn insert(&mut self, insertion: &str) {
        self.record();
        let byte = self.byte_offset(self.cursor);
        self.text.insert_str(byte, insertion);
        self.cursor += insertion.chars().count();
    }

    pub fn backspace(&mut self) {
        if let Some(previous) = self.cursor.checked_sub(1) {
            self.record();
            let at = self.byte_offset(previous);
            self.text.remove(at);
            self.cursor = previous;
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.text.chars().count() {
            self.record();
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
        if start == self.cursor {
            return;
        }
        self.record();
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
        if self.cursor == 0 {
            return;
        }
        self.record();
        self.text = self.text.chars().skip(self.cursor).collect();
        self.cursor = 0;
    }

    pub fn replace_chars(&mut self, start: usize, end: usize, insertion: &str, cursor: usize) {
        let chars: Vec<char> = self.text.chars().collect();
        let start = start.min(chars.len());
        let end = end.min(chars.len()).max(start);
        self.record();
        let mut next: String = chars[..start].iter().collect();
        next.push_str(insertion);
        next.extend(chars[end..].iter());
        self.text = next;
        let length = self.text.chars().count();
        self.cursor = cursor.min(length);
    }

    pub fn apply_native_edit(
        &mut self,
        from_utf16: usize,
        to_utf16: usize,
        replacement: &str,
        cursor_utf16: usize,
        expected_len_utf16: usize,
    ) -> bool {
        if expected_len_utf16 != self.utf16_len() {
            return false;
        }
        let start = self.utf16_to_char(from_utf16);
        let end = self.utf16_to_char(to_utf16).max(start);
        let cursor = self.utf16_to_char(cursor_utf16);
        if start == end && replacement.is_empty() {
            self.cursor = cursor;
            return true;
        }
        self.replace_chars(start, end, replacement, cursor);
        true
    }

    pub fn undo(&mut self) {
        if let Some(snapshot) = self.undo.pop() {
            self.text = snapshot.text;
            self.cursor = snapshot.cursor;
        }
    }

    fn utf16_to_char(&self, offset_utf16: usize) -> usize {
        let mut units = 0usize;
        for (index, character) in self.text.chars().enumerate() {
            if units >= offset_utf16 {
                return index;
            }
            units += character.len_utf16();
        }
        self.text.chars().count()
    }

    fn record(&mut self) {
        if self.undo.len() >= UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
        });
    }

    fn byte_offset(&self, chars: usize) -> usize {
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(index, _)| index)
    }
}

fn char_to_utf16(text: &str, chars: usize) -> usize {
    text.chars().take(chars).map(char::len_utf16).sum()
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
        assert_eq!(draft.cursor(), 4);
        draft.move_to_line(false);
        assert_eq!(draft.cursor(), 7);
    }

    #[test]
    fn native_edit_replaces_utf16_range_and_undo_restores() {
        let mut draft = Draft::new();
        draft.insert("a😀b");
        assert!(draft.apply_native_edit(1, 3, "x", 2, 4));
        assert_eq!(draft.text(), "axb");
        draft.undo();
        assert_eq!(draft.text(), "a😀b");
    }
}
