<?php
declare(strict_types=1);
namespace Fel\Lsp;

use Fel\Parser\{ParserFactory, ParseError};

final class Diagnostics {
    /** @return list<array> LSP Diagnostic objects */
    public function analyze(string $text): array {
        $parser = ParserFactory::fromSource($text);
        $parser->parseProgram();

        $out = [];
        foreach ($parser->errors() as $err) {
            /** @var ParseError $err */
            $start = Position::fromLexer($err->line, $err->col);
            $end   = ['line' => $start['line'], 'character' => $start['character'] + max(1, $err->length)];
            $out[] = [
                'range'    => ['start' => $start, 'end' => $end],
                'severity' => 1, // Error
                'source'   => 'fel',
                'message'  => $err->message,
            ];
        }
        return $out;
    }
}
