<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\Diagnostics;
use PHPUnit\Framework\TestCase;

final class DiagnosticsTest extends TestCase {
    public function test_clean_source_has_no_diagnostics(): void {
        $diags = (new Diagnostics())->analyze("let x = 1 + 2;");
        $this->assertSame([], $diags);
    }

    public function test_parse_error_becomes_diagnostic_with_range(): void {
        $diags = (new Diagnostics())->analyze("let x = ;");
        $this->assertNotEmpty($diags);
        $d = $diags[0];
        $this->assertSame(1, $d['severity']); // 1 = Error
        $this->assertArrayHasKey('range', $d);
        $this->assertArrayHasKey('start', $d['range']);
        $this->assertSame(0, $d['range']['start']['line']);
        $this->assertIsString($d['message']);
    }
}
