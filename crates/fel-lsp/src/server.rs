//! JSON-RPC dispatch loop — port of `Server.php`.

use std::io::{BufRead, Write};

use crate::{
    diagnostics,
    document::DocumentStore,
    handler,
    jsonrpc,
};

pub struct Server<W: Write> {
    docs: DocumentStore,
    writer: W,
    running: bool,
}

impl<W: Write> Server<W> {
    pub fn new(writer: W) -> Self {
        Self {
            docs: DocumentStore::new(),
            writer,
            running: true,
        }
    }

    pub fn run(&mut self, mut reader: impl BufRead) {
        while self.running {
            match jsonrpc::read_message(&mut reader) {
                None => break,
                Some(msg) => self.dispatch(&msg),
            }
        }
    }

    pub fn dispatch(&mut self, msg: &serde_json::Value) {
        let method = msg["method"].as_str().unwrap_or("");
        let id = msg.get("id");
        let params = &msg["params"];

        match method {
            "initialize" => {
                let caps = serde_json::json!({
                    "capabilities": {
                        "textDocumentSync": 1,
                        "hoverProvider": true,
                        "definitionProvider": true,
                        "completionProvider": {"triggerCharacters": ["."]},
                        "documentSymbolProvider": true,
                        "signatureHelpProvider": {"triggerCharacters": ["(", ","]}
                    }
                });
                self.reply(id.unwrap(), &caps);
            }

            "initialized" => {
                // notification — no reply
            }

            "textDocument/didOpen" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("").to_string();
                let text = params["textDocument"]["text"].as_str().unwrap_or("").to_string();
                self.docs.open(&uri, text);
                self.publish_diagnostics(&uri);
            }

            "textDocument/didChange" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("").to_string();
                let text = params["contentChanges"][0]["text"].as_str().unwrap_or("").to_string();
                self.docs.update(&uri, text);
                self.publish_diagnostics(&uri);
            }

            "textDocument/didClose" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                self.docs.close(uri);
            }

            "textDocument/hover" => {
                let result = handler::hover::handle(params, &self.docs);
                self.reply(id.unwrap(), &result);
            }

            "textDocument/completion" => {
                let result = handler::completion::handle(params, &self.docs);
                self.reply(id.unwrap(), &result);
            }

            "textDocument/definition" => {
                let result = handler::definition::handle(params, &self.docs);
                self.reply(id.unwrap(), &result);
            }

            "textDocument/documentSymbol" => {
                let result = handler::document_symbol::handle(params, &self.docs);
                self.reply(id.unwrap(), &result);
            }

            "textDocument/signatureHelp" => {
                let result = handler::signature_help::handle(params, &self.docs);
                self.reply(id.unwrap(), &result);
            }

            "shutdown" => {
                self.reply(id.unwrap(), &serde_json::Value::Null);
            }

            "exit" => {
                self.running = false;
            }

            _ => {
                if let Some(id_val) = id {
                    let err = serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id_val,
                        "error": {"code": -32601, "message": format!("Method not found: {}", method)}
                    });
                    self.send(&err);
                }
            }
        }
    }

    fn reply(&mut self, id: &serde_json::Value, result: &serde_json::Value) {
        let msg = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result
        });
        self.send(&msg);
    }

    fn publish_diagnostics(&mut self, uri: &str) {
        let text = self.docs.text(uri).unwrap_or("").to_string();
        let diags = diagnostics::analyze(&text);
        let notif = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": uri,
                "diagnostics": diags
            }
        });
        self.send(&notif);
    }

    fn send(&mut self, msg: &serde_json::Value) {
        let framed = jsonrpc::encode(msg);
        let _ = self.writer.write_all(framed.as_bytes());
        let _ = self.writer.flush();
    }
}
