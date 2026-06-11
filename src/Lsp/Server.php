<?php
declare(strict_types=1);
namespace Fel\Lsp;

final class Server {
    private DocumentStore $docs;
    private Diagnostics $diagnostics;
    private bool $running = true;

    /**
     * @param resource $in
     * @param resource $out
     */
    public function __construct(
        private $in,
        private $out,
    ) {
        $this->docs = new DocumentStore();
        $this->diagnostics = new Diagnostics();
    }

    public function run(): void {
        while ($this->running) {
            $msg = JsonRpc::readMessage($this->in);
            if ($msg === null) {
                break; // EOF
            }
            $this->dispatch($msg);
        }
    }

    private function dispatch(array $msg): void {
        $method = $msg['method'] ?? null;
        $id     = $msg['id'] ?? null;
        $params = $msg['params'] ?? [];

        switch ($method) {
            case 'initialize':
                $this->reply($id, [
                    'capabilities' => [
                        'textDocumentSync'   => 1, // full
                        'hoverProvider'          => true,
                        'definitionProvider'     => true,
                        'completionProvider'     => ['triggerCharacters' => ['.']],
                        'documentSymbolProvider' => true,
                        'signatureHelpProvider'  => ['triggerCharacters' => ['(', ',']],
                    ],
                ]);
                break;

            case 'initialized':
                break; // notification, no reply

            case 'textDocument/didOpen':
                $td = $params['textDocument'];
                $this->docs->open($td['uri'], $td['text']);
                $this->publishDiagnostics($td['uri']);
                break;

            case 'textDocument/didChange':
                $uri  = $params['textDocument']['uri'];
                $text = $params['contentChanges'][0]['text'] ?? '';
                $this->docs->update($uri, $text);
                $this->publishDiagnostics($uri);
                break;

            case 'textDocument/didClose':
                $this->docs->close($params['textDocument']['uri']);
                break;

            case 'textDocument/hover':
                $this->reply($id, (new Handler\Hover())->handle($params, $this->docs));
                break;

            case 'textDocument/completion':
                $this->reply($id, (new Handler\Completion())->handle($params, $this->docs));
                break;

            case 'textDocument/definition':
                $this->reply($id, (new Handler\Definition())->handle($params, $this->docs));
                break;

            case 'textDocument/documentSymbol':
                $this->reply($id, (new Handler\DocumentSymbol())->handle($params, $this->docs));
                break;

            case 'textDocument/signatureHelp':
                $this->reply($id, (new Handler\SignatureHelp())->handle($params, $this->docs));
                break;

            case 'shutdown':
                $this->reply($id, null);
                break;

            case 'exit':
                $this->running = false;
                break;

            default:
                if ($id !== null) {
                    // request we don't handle -> MethodNotFound
                    $this->send([
                        'jsonrpc' => '2.0',
                        'id'      => $id,
                        'error'   => ['code' => -32601, 'message' => "Method not found: {$method}"],
                    ]);
                }
        }
    }

    private function publishDiagnostics(string $uri): void {
        $text = $this->docs->text($uri) ?? '';
        $this->send([
            'jsonrpc' => '2.0',
            'method'  => 'textDocument/publishDiagnostics',
            'params'  => [
                'uri'         => $uri,
                'diagnostics' => $this->diagnostics->analyze($text),
            ],
        ]);
    }

    private function reply($id, $result): void {
        $this->send(['jsonrpc' => '2.0', 'id' => $id, 'result' => $result]);
    }

    private function send(array $message): void {
        fwrite($this->out, JsonRpc::encode($message));
    }
}
