use fel_token::{lookup_keyword, Span, Token, TokenType};

pub struct Lexer {
    input: Vec<u8>,
    position: usize,      // index of current char `ch`
    read_position: usize, // next index to read
    ch: u8,               // 0 == EOF sentinel
    line: u32,
    col: u32,
}

impl Lexer {
    pub fn new(input: &str) -> Self {
        let mut l = Lexer {
            input: input.as_bytes().to_vec(),
            position: 0,
            read_position: 0,
            ch: 0,
            line: 1,
            col: 0,
        };
        l.read_char();
        l
    }

    pub fn next_token(&mut self) -> Token {
        self.skip_whitespace_and_comments();
        let line = self.line;
        let col = self.col;

        // Tokens whose readers already advance past their last char.
        // Everything else advances exactly once after the match.
        match self.ch {
            b'"' => {
                let (s, closed) = self.read_string();
                let (ty, literal) = if closed {
                    (TokenType::Str, s)
                } else {
                    // Keep the quote, so that the parser can tell what is wrong.
                    let first_line = s.lines().next().unwrap_or("");
                    (TokenType::Illegal, format!("\"{first_line}"))
                };
                let len = literal.len().max(1) as u32;
                Token::new(ty, literal, Span::new(line, col, len))
            }
            b'=' => match self.peek_char() {
                b'=' => self.two_char(TokenType::Eq, line, col),
                b'>' => self.two_char(TokenType::FatArrow, line, col),
                _ => self.one_char(TokenType::Assign, b'=', line, col),
            },
            b'!' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::NotEq, line, col)
                } else {
                    self.one_char(TokenType::Bang, b'!', line, col)
                }
            }
            b'<' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::LtEq, line, col)
                } else {
                    self.one_char(TokenType::Lt, b'<', line, col)
                }
            }
            b'>' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::GtEq, line, col)
                } else {
                    self.one_char(TokenType::Gt, b'>', line, col)
                }
            }
            b'&' => {
                if self.peek_char() == b'&' {
                    self.two_char(TokenType::And, line, col)
                } else {
                    self.one_char(TokenType::Illegal, b'&', line, col)
                }
            }
            b'|' => {
                if self.peek_char() == b'|' {
                    self.two_char(TokenType::Or, line, col)
                } else {
                    self.one_char(TokenType::Illegal, b'|', line, col)
                }
            }
            b'+' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::PlusAssign, line, col)
                } else {
                    self.one_char(TokenType::Plus, b'+', line, col)
                }
            }
            b'-' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::MinusAssign, line, col)
                } else {
                    self.one_char(TokenType::Minus, b'-', line, col)
                }
            }
            b'*' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::AsteriskAssign, line, col)
                } else {
                    self.one_char(TokenType::Asterisk, b'*', line, col)
                }
            }
            b'/' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::SlashAssign, line, col)
                } else {
                    self.one_char(TokenType::Slash, b'/', line, col)
                }
            }
            b'%' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::PercentAssign, line, col)
                } else {
                    self.one_char(TokenType::Percent, b'%', line, col)
                }
            }
            b';' => self.one_char(TokenType::Semicolon, b';', line, col),
            b'(' => self.one_char(TokenType::LParen, b'(', line, col),
            b')' => self.one_char(TokenType::RParen, b')', line, col),
            b',' => self.one_char(TokenType::Comma, b',', line, col),
            b'{' => self.one_char(TokenType::LBrace, b'{', line, col),
            b'}' => self.one_char(TokenType::RBrace, b'}', line, col),
            b'[' => self.one_char(TokenType::LBracket, b'[', line, col),
            b']' => self.one_char(TokenType::RBracket, b']', line, col),
            b':' => self.one_char(TokenType::Colon, b':', line, col),
            b'.' => self.one_char(TokenType::Dot, b'.', line, col),
            0 => Token::new(TokenType::Eof, "", Span::new(line, col, 1)),
            _ => self.read_ident_or_number(line, col),
        }
    }

    /// Single-char delimiter/operator: build token, then advance one char.
    fn one_char(&mut self, ty: TokenType, ch: u8, line: u32, col: u32) -> Token {
        let tok = Token::new(ty, (ch as char).to_string(), Span::new(line, col, 1));
        self.read_char();
        tok
    }

    /// Two-char operator: literal = ch + peek, advance twice.
    fn two_char(&mut self, ty: TokenType, line: u32, col: u32) -> Token {
        let first = self.ch;
        self.read_char();
        let literal = format!("{}{}", first as char, self.ch as char);
        self.read_char();
        Token::new(ty, literal, Span::new(line, col, 2))
    }

    fn read_ident_or_number(&mut self, line: u32, col: u32) -> Token {
        if is_letter(self.ch) {
            let literal = self.read_identifier();
            let ty = lookup_keyword(&literal);
            let len = literal.len().max(1) as u32;
            return Token::new(ty, literal, Span::new(line, col, len));
        }
        if is_digit(self.ch) {
            let (literal, is_float) = self.read_number();
            let ty = if is_float {
                TokenType::Float
            } else {
                TokenType::Int
            };
            let len = literal.len().max(1) as u32;
            return Token::new(ty, literal, Span::new(line, col, len));
        }
        let ch = self.ch;
        self.read_char();
        Token::new(
            TokenType::Illegal,
            (ch as char).to_string(),
            Span::new(line, col, 1),
        )
    }

    fn read_char(&mut self) {
        self.ch = if self.read_position >= self.input.len() {
            0
        } else {
            self.input[self.read_position]
        };
        self.position = self.read_position;
        self.read_position += 1;
        if self.ch == b'\n' {
            self.line += 1;
            self.col = 0;
        } else {
            self.col += 1;
        }
    }

    fn peek_char(&self) -> u8 {
        if self.read_position >= self.input.len() {
            0
        } else {
            self.input[self.read_position]
        }
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            while matches!(self.ch, b' ' | b'\t' | b'\n' | b'\r') {
                self.read_char();
            }
            if self.ch == b'/' && self.peek_char() == b'/' {
                while self.ch != b'\n' && self.ch != 0 {
                    self.read_char();
                }
                continue;
            }
            break;
        }
    }

    fn read_identifier(&mut self) -> String {
        let start = self.position;
        while is_letter(self.ch) || (self.position > start && is_digit(self.ch)) {
            self.read_char();
        }
        String::from_utf8_lossy(&self.input[start..self.position]).into_owned()
    }

    fn read_number(&mut self) -> (String, bool) {
        let start = self.position;
        while is_digit(self.ch) {
            self.read_char();
        }
        if self.ch == b'.' && is_digit(self.peek_char()) {
            self.read_char();
            while is_digit(self.ch) {
                self.read_char();
            }
            let lit = String::from_utf8_lossy(&self.input[start..self.position]).into_owned();
            return (lit, true);
        }
        let lit = String::from_utf8_lossy(&self.input[start..self.position]).into_owned();
        (lit, false)
    }

    /// Reads a string and whether it has a closing quote.
    fn read_string(&mut self) -> (String, bool) {
        let mut result = Vec::new();
        self.read_char(); // skip opening quote
        while self.ch != b'"' && self.ch != 0 {
            if self.ch == b'\\' {
                self.read_char();
                match self.ch {
                    b'n' => result.push(b'\n'),
                    b't' => result.push(b'\t'),
                    b'"' => result.push(b'"'),
                    b'\\' => result.push(b'\\'),
                    other => {
                        result.push(b'\\');
                        result.push(other);
                    }
                }
            } else {
                result.push(self.ch);
            }
            self.read_char();
        }
        let closed = self.ch == b'"';
        self.read_char(); // skip closing quote
        (String::from_utf8_lossy(&result).into_owned(), closed)
    }
}

fn is_letter(ch: u8) -> bool {
    ch.is_ascii_alphabetic() || ch == b'_'
}

fn is_digit(ch: u8) -> bool {
    ch.is_ascii_digit()
}

pub fn tokenize(input: &str) -> Vec<Token> {
    let mut lexer = Lexer::new(input);
    let mut out = Vec::new();
    loop {
        let tok = lexer.next_token();
        let is_eof = tok.ty == TokenType::Eof;
        out.push(tok);
        if is_eof {
            break;
        }
    }
    out
}
