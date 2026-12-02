//! Single-line text editing state.

use crate::store::MAX_TEXT_CHARS as MAX_TITLE_CHARS;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextEdit {
    pub text: String,
    /// Caret position as a char index (0..=char count).
    pub caret: usize,
}

impl TextEdit {
    pub fn new(text: &str) -> TextEdit {
        let caret = text.chars().count();
        TextEdit {
            text: text.to_string(),
            caret,
        }
    }

    pub fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn byte_at(&self, char_index: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_index)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    pub fn insert(&mut self, c: char) -> bool {
        if c.is_control() || self.len() >= MAX_TITLE_CHARS {
            return false;
        }
        self.caret = self.caret.min(self.len());
        let b = self.byte_at(self.caret);
        self.text.insert(b, c);
        self.caret += 1;
        true
    }

    pub fn insert_str(&mut self, s: &str) -> bool {
        let mut changed = false;
        for c in s.chars() {
            let c = if c == '\n' || c == '\r' || c == '\t' {
                ' '
            } else {
                c
            };
            changed |= self.insert(c);
        }
        changed
    }

    pub fn backspace(&mut self) -> bool {
        self.caret = self.caret.min(self.len());
        if self.caret == 0 {
            return false;
        }
        let b = self.byte_at(self.caret - 1);
        self.text.remove(b);
        self.caret -= 1;
        true
    }

    /// Deletes the word before the caret (Ctrl+Backspace).
    pub fn backspace_word(&mut self) -> bool {
        let start = self.caret;
        while self.caret > 0 && self.char_before().is_some_and(|c| c == ' ') {
            self.backspace();
        }
        while self.caret > 0 && self.char_before().is_some_and(|c| c != ' ') {
            self.backspace();
        }
        self.caret != start
    }

    fn char_before(&self) -> Option<char> {
        if self.caret == 0 {
            None
        } else {
            self.text.chars().nth(self.caret - 1)
        }
    }

    pub fn delete(&mut self) -> bool {
        if self.caret >= self.len() {
            return false;
        }
        let b = self.byte_at(self.caret);
        self.text.remove(b);
        true
    }

    pub fn left(&mut self) {
        self.caret = self.caret.min(self.len()).saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.caret = (self.caret + 1).min(self.len());
    }

    pub fn home(&mut self) {
        self.caret = 0;
    }

    pub fn end(&mut self) {
        self.caret = self.len();
    }

    pub fn set_caret(&mut self, i: usize) {
        self.caret = i.min(self.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_sequence_with_unicode() {
        let mut t = TextEdit::new("");
        for c in "héllo".chars() {
            t.insert(c);
        }
        assert_eq!(t.text, "héllo");
        t.left();
        t.left();
        t.left();
        t.backspace();
        assert_eq!(t.text, "hllo");
        t.insert('é');
        assert_eq!(t.text, "héllo");
        t.delete();
        assert_eq!(t.text, "hélo");
        t.home();
        assert!(!t.backspace());
        t.end();
        assert!(!t.delete());
        t.left();
        t.right();
        t.right();
        assert_eq!(t.caret, 4);
        assert!(!t.insert('\u{7}'));
        t.insert_str(" a\nb");
        assert_eq!(t.text, "hélo a b");
        assert!(t.backspace_word());
        assert_eq!(t.text, "hélo a ");
        assert!(t.backspace_word());
        assert_eq!(t.text, "hélo ");
        t.set_caret(999);
        assert_eq!(t.caret, 5);
    }

    #[test]
    fn length_limit() {
        let mut t = TextEdit::new(&"x".repeat(MAX_TITLE_CHARS));
        assert!(!t.insert('y'));
        assert_eq!(t.len(), MAX_TITLE_CHARS);
    }
}
