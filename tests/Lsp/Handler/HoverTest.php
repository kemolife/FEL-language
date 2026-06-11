<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp\Handler;

use Fel\Lsp\Handler\Hover;
use Fel\Lsp\DocumentStore;
use PHPUnit\Framework\TestCase;

final class HoverTest extends TestCase {
    public function test_hover_on_builtin_shows_builtin_label(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let y = map(x, f);");
        $res = (new Hover())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 0, 'character' => 9]],
            $store
        );
        $this->assertNotNull($res);
        $this->assertStringContainsString('builtin', strtolower($res['contents']['value']));
        $this->assertStringContainsString('map', $res['contents']['value']);
    }

    public function test_hover_on_user_function_shows_signature(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let add = fn(a, b) { a + b };\nlet r = add(1, 2);");
        // usage of `add` on line 1, char 9
        $res = (new Hover())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 1, 'character' => 9]],
            $store
        );
        $this->assertNotNull($res);
        $this->assertStringContainsString('function: add(a, b)', $res['contents']['value']);
    }

    public function test_hover_off_identifier_returns_null(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let y = 1;");
        $res = (new Hover())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 0, 'character' => 0]],
            $store
        );
        $this->assertNull($res);
    }
}
