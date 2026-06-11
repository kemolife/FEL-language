<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\{Server, JsonRpc};
use PHPUnit\Framework\TestCase;

final class ServerTest extends TestCase {
    /** Feed framed messages through in-memory streams, collect responses. */
    private function drive(array $messages): array {
        $in  = fopen('php://memory', 'r+');
        $out = fopen('php://memory', 'r+');
        foreach ($messages as $m) {
            fwrite($in, JsonRpc::encode($m));
        }
        rewind($in);

        (new Server($in, $out))->run();

        rewind($out);
        $responses = [];
        while (($msg = JsonRpc::readMessage($out)) !== null) {
            $responses[] = $msg;
        }
        return $responses;
    }

    public function test_initialize_advertises_capabilities(): void {
        $resp = $this->drive([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
        ]);
        $caps = $resp[0]['result']['capabilities'];
        $this->assertArrayHasKey('hoverProvider', $caps);
        $this->assertArrayHasKey('completionProvider', $caps);
        $this->assertArrayHasKey('definitionProvider', $caps);
        $this->assertSame(1, $caps['textDocumentSync']);
    }

    public function test_didopen_publishes_diagnostics_for_broken_source(): void {
        $resp = $this->drive([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
            ['jsonrpc' => '2.0', 'method' => 'textDocument/didOpen', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel', 'text' => "let x = ;"],
            ]],
        ]);
        $diag = array_values(array_filter(
            $resp,
            fn($m) => ($m['method'] ?? '') === 'textDocument/publishDiagnostics'
        ));
        $this->assertNotEmpty($diag);
        $this->assertNotEmpty($diag[0]['params']['diagnostics']);
    }
}
