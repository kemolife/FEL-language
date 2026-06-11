<?php
declare(strict_types=1);
namespace Fel\Lsp;

use Fel\Ast\Node\{Program, Identifier};
use Fel\Token\Token;

final class AstLocator {
    /** Find the Identifier whose token covers 0-based ($line,$char), or null. */
    public function identifierAt(Program $program, int $line, int $char): ?Identifier {
        foreach ($this->allIdentifiers($program) as $id) {
            $tokLine = $id->token->line - 1;          // to 0-based
            $tokCol  = max(0, $id->token->col - 1);    // to 0-based
            $len     = strlen($id->value);
            if ($line === $tokLine && $char >= $tokCol && $char <= $tokCol + $len) {
                return $id;
            }
        }
        return null;
    }

    /** @return list<Identifier> every Identifier in the tree (depth-first) */
    public function allIdentifiers(object $node): array {
        $found = [];
        $this->collect($node, $found);
        return $found;
    }

    private function collect($value, array &$found): void {
        if ($value instanceof Identifier) {
            $found[] = $value;
        }
        if (is_array($value)) {
            foreach ($value as $v) {
                $this->collect($v, $found);
            }
            return;
        }
        if (!is_object($value)) {
            return;
        }
        // walk public properties (AST children are public readonly), skip Token
        $ref = new \ReflectionObject($value);
        foreach ($ref->getProperties(\ReflectionProperty::IS_PUBLIC) as $prop) {
            $child = $prop->getValue($value);
            if ($child instanceof Token) {
                continue;
            }
            if (is_object($child) || is_array($child)) {
                $this->collect($child, $found);
            }
        }
    }
}
