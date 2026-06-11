<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\{Server, JsonRpc};
use PHPUnit\Framework\TestCase;

final class ServerHandlersTest extends TestCase {
    private function drive(array $messages): array {
        $in  = fopen('php://memory', 'r+');
        $out = fopen('php://memory', 'r+');
        foreach ($messages as $m) { fwrite($in, JsonRpc::encode($m)); }
        rewind($in);
        (new Server($in, $out))->run();
        rewind($out);
        $r = [];
        while (($m = JsonRpc::readMessage($out)) !== null) { $r[] = $m; }
        return $r;
    }

    public function test_completion_request_returns_items(): void {
        $resp = $this->drive([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
            ['jsonrpc' => '2.0', 'method' => 'textDocument/didOpen', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel', 'text' => "let x = 1;"]]],
            ['jsonrpc' => '2.0', 'id' => 2, 'method' => 'textDocument/completion', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel'],
                'position' => ['line' => 0, 'character' => 9]]],
        ]);
        $completion = array_values(array_filter($resp, fn($m) => ($m['id'] ?? null) === 2));
        $labels = array_column($completion[0]['result'], 'label');
        $this->assertContains('display', $labels);
    }

    public function test_document_symbol_request_returns_symbols(): void {
        $resp = $this->drive([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
            ['jsonrpc' => '2.0', 'method' => 'textDocument/didOpen', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel', 'text' => "let n = 1;\nstruct Point { x, y }"]]],
            ['jsonrpc' => '2.0', 'id' => 4, 'method' => 'textDocument/documentSymbol', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel']]],
        ]);
        $ds = array_values(array_filter($resp, fn($m) => ($m['id'] ?? null) === 4));
        $names = array_column($ds[0]['result'], 'name');
        $this->assertContains('n', $names);
        $this->assertContains('Point', $names);
    }

    public function test_signature_help_request_returns_signature(): void {
        $resp = $this->drive([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
            ['jsonrpc' => '2.0', 'method' => 'textDocument/didOpen', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel', 'text' => "let r = map("]]],
            ['jsonrpc' => '2.0', 'id' => 5, 'method' => 'textDocument/signatureHelp', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel'],
                'position' => ['line' => 0, 'character' => 12]]],
        ]);
        $sh = array_values(array_filter($resp, fn($m) => ($m['id'] ?? null) === 5));
        $this->assertSame('map(array, fn)', $sh[0]['result']['signatures'][0]['label']);
    }

    public function test_definition_request_resolves_let(): void {
        $resp = $this->drive([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
            ['jsonrpc' => '2.0', 'method' => 'textDocument/didOpen', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel', 'text' => "let total = 5;\nlet other = total;"]]],
            ['jsonrpc' => '2.0', 'id' => 3, 'method' => 'textDocument/definition', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel'],
                'position' => ['line' => 1, 'character' => 13]]],
        ]);
        $def = array_values(array_filter($resp, fn($m) => ($m['id'] ?? null) === 3));
        $this->assertSame(0, $def[0]['result']['range']['start']['line']);
    }
}
