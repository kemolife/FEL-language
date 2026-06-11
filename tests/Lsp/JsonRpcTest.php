<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\JsonRpc;
use PHPUnit\Framework\TestCase;

final class JsonRpcTest extends TestCase {
    public function test_encode_prepends_content_length_header(): void {
        $frame = JsonRpc::encode(['jsonrpc' => '2.0', 'id' => 1, 'result' => null]);
        $this->assertStringStartsWith('Content-Length: ', $frame);
        $this->assertStringContainsString("\r\n\r\n", $frame);
    }

    public function test_round_trip_through_stream(): void {
        $msg    = ['jsonrpc' => '2.0', 'method' => 'ping', 'params' => ['a' => 1]];
        $stream = fopen('php://memory', 'r+');
        fwrite($stream, JsonRpc::encode($msg));
        rewind($stream);

        $decoded = JsonRpc::readMessage($stream);
        $this->assertSame('ping', $decoded['method']);
        $this->assertSame(1, $decoded['params']['a']);
    }

    public function test_returns_null_at_eof(): void {
        $stream = fopen('php://memory', 'r+');
        $this->assertNull(JsonRpc::readMessage($stream));
    }
}
