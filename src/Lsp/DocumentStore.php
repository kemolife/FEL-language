<?php
declare(strict_types=1);
namespace Fel\Lsp;

use Fel\Parser\ParserFactory;
use Fel\Ast\Node\Program;

final class DocumentStore {
    /** @var array<string, string> */
    private array $text = [];
    /** @var array<string, Program> */
    private array $ast = [];
    /** @var array<string, Program> */
    private array $lastGood = [];

    public function open(string $uri, string $text): void {
        $this->set($uri, $text);
    }

    public function update(string $uri, string $text): void {
        $this->set($uri, $text);
    }

    public function close(string $uri): void {
        unset($this->text[$uri], $this->ast[$uri], $this->lastGood[$uri]);
    }

    public function text(string $uri): ?string {
        return $this->text[$uri] ?? null;
    }

    public function ast(string $uri): ?Program {
        return $this->ast[$uri] ?? null;
    }

    public function lastGoodAst(string $uri): ?Program {
        return $this->lastGood[$uri] ?? ($this->ast[$uri] ?? null);
    }

    private function set(string $uri, string $text): void {
        $this->text[$uri] = $text;
        $parser = ParserFactory::fromSource($text);
        $program = $parser->parseProgram();
        $this->ast[$uri] = $program;
        if (empty($parser->errors())) {
            $this->lastGood[$uri] = $program;
        }
    }
}
