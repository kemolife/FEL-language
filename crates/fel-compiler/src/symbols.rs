use inkwell::values::PointerValue;

pub struct SymbolTable<'ctx> {
    scopes: Vec<Vec<(String, PointerValue<'ctx>)>>,
}

impl<'ctx> SymbolTable<'ctx> {
    pub fn new() -> Self {
        SymbolTable {
            scopes: vec![Vec::new()],
        }
    }
    pub fn push(&mut self) {
        self.scopes.push(Vec::new());
    }
    pub fn pop(&mut self) {
        self.scopes.pop();
    }
    pub fn define(&mut self, name: &str, val: PointerValue<'ctx>) {
        let top = self.scopes.last_mut().unwrap();
        top.push((name.to_string(), val));
    }
    pub fn resolve(&self, name: &str) -> Option<PointerValue<'ctx>> {
        for scope in self.scopes.iter().rev() {
            for (n, v) in scope.iter().rev() {
                if n == name {
                    return Some(*v);
                }
            }
        }
        None
    }
}

impl<'ctx> Default for SymbolTable<'ctx> {
    fn default() -> Self {
        Self::new()
    }
}
