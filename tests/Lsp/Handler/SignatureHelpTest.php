<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp\Handler;

use Fel\Lsp\Handler\SignatureHelp;
use Fel\Lsp\DocumentStore;
use PHPUnit\Framework\TestCase;

final class SignatureHelpTest extends TestCase {
    private function sig(string $src, int $line, int $char) {
        $store = new DocumentStore();
        $store->open('file:///a.fel', $src);
        return (new SignatureHelp())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => $line, 'character' => $char]],
            $store
        );
    }

    public function test_builtin_signature_first_param(): void {
        // cursor right after `map(`
        $res = $this->sig("let r = map(", 0, 12);
        $this->assertNotNull($res);
        $this->assertSame('map(array, fn)', $res['signatures'][0]['label']);
        $this->assertSame(0, $res['activeParameter']);
    }

    public function test_active_param_advances_after_comma(): void {
        // cursor after the comma in reduce(xs,
        $res = $this->sig("let r = reduce(xs, ", 0, 19);
        $this->assertNotNull($res);
        $this->assertSame('reduce(array, fn, start)', $res['signatures'][0]['label']);
        $this->assertSame(1, $res['activeParameter']);
    }

    public function test_user_function_signature(): void {
        $src = "let add = fn(a, b) { a + b };\nlet r = add(";
        $res = $this->sig($src, 1, 12);
        $this->assertNotNull($res);
        $this->assertSame('add(a, b)', $res['signatures'][0]['label']);
    }

    public function test_outside_call_returns_null(): void {
        $this->assertNull($this->sig("let x = 1;", 0, 9));
    }
}
