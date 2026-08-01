use fel_ast::Program;
use fel_parser::parse;
use std::collections::HashMap;

#[derive(Default)]
pub struct DocumentStore {
    text: HashMap<String, String>,
    ast: HashMap<String, Program>,
    last_good: HashMap<String, Program>,
}

impl DocumentStore {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn open(&mut self, uri: &str, text: String) {
        self.set(uri, text);
    }
    pub fn update(&mut self, uri: &str, text: String) {
        self.set(uri, text);
    }
    pub fn close(&mut self, uri: &str) {
        self.text.remove(uri);
        self.ast.remove(uri);
        self.last_good.remove(uri);
    }
    pub fn text(&self, uri: &str) -> Option<&str> {
        self.text.get(uri).map(|s| s.as_str())
    }
    pub fn ast(&self, uri: &str) -> Option<&Program> {
        self.ast.get(uri)
    }
    pub fn last_good_ast(&self, uri: &str) -> Option<&Program> {
        self.last_good.get(uri).or_else(|| self.ast.get(uri))
    }
    fn set(&mut self, uri: &str, text: String) {
        let (program, errors) = parse(&text);
        if errors.is_empty() {
            self.last_good.insert(uri.to_string(), program.clone());
        }
        self.ast.insert(uri.to_string(), program);
        self.text.insert(uri.to_string(), text);
    }
}
