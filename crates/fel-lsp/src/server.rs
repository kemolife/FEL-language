//! JSON-RPC dispatch loop — port of `Server.php`.

use std::io::{BufRead, Write};

use crate::{diagnostics, document::DocumentStore, handler, jsonrpc};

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
        // Extract id as an owned Value: absent id becomes null (matches PHP `$id = $msg['id'] ?? null`).
        let id = msg.get("id").cloned().unwrap_or(serde_json::Value::Null);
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
                self.reply(&id, &caps);
            }

            "initialized" => {
                // notification — no reply
            }

            "textDocument/didOpen" => {
                let uri = params["textDocument"]["uri"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let text = params["textDocument"]["text"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                self.docs.open(&uri, text);
                self.publish_diagnostics(&uri);
            }

            "textDocument/didChange" => {
                let uri = params["textDocument"]["uri"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                // Guard: only update if a text change is actually present — never blank the
                // document on a malformed message (matches PHP full-sync expectation).
                if let Some(text) = params["contentChanges"][0]["text"].as_str() {
                    self.docs.update(&uri, text.to_string());
                    self.publish_diagnostics(&uri);
                }
            }

            "textDocument/didClose" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                self.docs.close(uri);
            }

            "textDocument/hover" => {
                let result = handler::hover::handle(params, &self.docs);
                self.reply(&id, &result);
            }

            "textDocument/completion" => {
                let result = handler::completion::handle(params, &self.docs);
                self.reply(&id, &result);
            }

            "textDocument/definition" => {
                let result = handler::definition::handle(params, &self.docs);
                self.reply(&id, &result);
            }

            "textDocument/documentSymbol" => {
                let result = handler::document_symbol::handle(params, &self.docs);
                self.reply(&id, &result);
            }

            "textDocument/signatureHelp" => {
                let result = handler::signature_help::handle(params, &self.docs);
                self.reply(&id, &result);
            }

            "shutdown" => {
                self.reply(&id, &serde_json::Value::Null);
            }

            "exit" => {
                self.running = false;
            }

            _ => {
                // Only reply to unknown methods that carried an id (PHP: `if ($id !== null)`).
                if !id.is_null() {
                    let err = serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id,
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
