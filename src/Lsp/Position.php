<?php
declare(strict_types=1);
namespace Fel\Lsp;

final class Position {
    /** @return array{0:int,1:int} [line, character] both 0-based */
    public static function offsetToLineChar(string $text, int $offset): array {
        $offset = max(0, min($offset, strlen($text)));
        $before = substr($text, 0, $offset);
        $line   = substr_count($before, "\n");
        $nl     = strrpos($before, "\n");
        $char   = $nl === false ? $offset : $offset - $nl - 1;
        return [$line, $char];
    }

    public static function lineCharToOffset(string $text, int $line, int $char): int {
        $lines  = explode("\n", $text);
        $offset = 0;
        for ($i = 0; $i < $line && $i < count($lines); $i++) {
            $offset += strlen($lines[$i]) + 1; // +1 for the newline
        }
        return $offset + $char;
    }

    /** Convert 1-based lexer line/col to 0-based LSP position. */
    public static function fromLexer(int $line1, int $col1): array {
        return ['line' => max(0, $line1 - 1), 'character' => max(0, $col1 - 1)];
    }
}
