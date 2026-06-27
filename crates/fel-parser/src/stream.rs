use fel_lexer::Lexer;
use fel_token::{Token, TokenType};

pub struct TokenStream {
    lexer: Lexer,
    cur: Token,
    buffer: Vec<Token>, // lookahead, index 0 == peek(1)
}

impl TokenStream {
    pub fn new(input: &str) -> Self {
        let mut lexer = Lexer::new(input);
        let cur = lexer.next_token();
        let first_peek = lexer.next_token();
        TokenStream {
            lexer,
            cur,
            buffer: vec![first_peek],
        }
    }

    pub fn cur(&self) -> &Token {
        &self.cur
    }

    pub fn peek(&mut self) -> &Token {
        self.peek_at(1)
    }

    pub fn peek_at(&mut self, n: usize) -> &Token {
        while self.buffer.len() < n {
            let t = self.lexer.next_token();
            self.buffer.push(t);
        }
        &self.buffer[n - 1]
    }

    pub fn next(&mut self) {
        // pop front of buffer into cur; refill if empty
        self.cur = self.buffer.remove(0);
        if self.buffer.is_empty() {
            let t = self.lexer.next_token();
            self.buffer.push(t);
        }
    }

    pub fn cur_is(&self, t: TokenType) -> bool {
        self.cur.ty == t
    }

    pub fn peek_is(&mut self, t: TokenType) -> bool {
        self.peek().ty == t
    }
}
