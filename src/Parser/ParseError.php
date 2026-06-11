<?php
declare(strict_types=1);
namespace Fel\Parser;

final readonly class ParseError {
    public function __construct(
        public string $message,
        public int    $line,    // 1-based
        public int    $col,     // 1-based
        public int    $length,  // offending token literal length (>=1)
    ) {}

    public function __toString(): string {
        return "{$this->message} (line {$this->line})";
    }
}
