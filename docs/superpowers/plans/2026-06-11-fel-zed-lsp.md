# FEL Zed Extension + LSP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give FEL full editor support in Zed — syntax highlighting/outline/folding via a tree-sitter grammar, plus live diagnostics, autocomplete, hover, and go-to-definition via a PHP language server that reuses FEL's existing Lexer + Parser.

**Architecture:** Three components. (1) `tree-sitter-fel/` grammar for syntax. (2) `editors/zed-fel/` thin Rust→WASM extension that registers `.fel` and spawns the server. (3) `src/Lsp/` + `bin/fel-lsp` PHP JSON-RPC server reusing `Fel\Lexer` + `Fel\Parser`. Server analyzes single documents; AST nodes already carry `Token` positions (`line`/`col`).

**Tech Stack:** PHP 8.1+ (server, PHPUnit tests), JavaScript (tree-sitter grammar), Rust (Zed extension), JSON-RPC over stdio.

**Toolchain note:** PHP 8.4 + PHPUnit 10 + cargo/rustc are installed. The tree-sitter CLI is NOT — Phase 4 installs it via `npx tree-sitter-cli`. Zed itself is needed only for manual end-to-end (Phase 6).

---

## File Structure

**Phase 1 — structured parse errors (PHP, prerequisite)**
- Create: `src/Parser/ParseError.php` — value object: message + line + col + length, `__toString()` for back-compat.
- Modify: `src/Parser/Parser.php` — collect `ParseError[]` via an `addError()` helper instead of strings.
- Test: `tests/Parser/ParseErrorTest.php`

**Phase 2 — LSP core (PHP)**
- Create: `src/Lsp/Position.php` — byte-offset ↔ `{line, character}` (0-based) conversion.
- Create: `src/Lsp/Diagnostics.php` — `analyze(text): array` of LSP diagnostic arrays.
- Create: `src/Lsp/JsonRpc.php` — frame encode/decode (`Content-Length` + JSON over streams).
- Create: `src/Lsp/DocumentStore.php` — uri → text + cached AST.
- Create: `src/Lsp/Server.php` — main loop, method dispatch, capabilities.
- Create: `bin/fel-lsp` — executable entrypoint.
- Test: `tests/Lsp/PositionTest.php`, `tests/Lsp/DiagnosticsTest.php`, `tests/Lsp/JsonRpcTest.php`, `tests/Lsp/ServerTest.php`

**Phase 3 — LSP feature handlers (PHP)**
- Create: `src/Lsp/AstLocator.php` — find innermost AST node at a `{line, character}`.
- Create: `src/Lsp/Handler/Hover.php`, `src/Lsp/Handler/Completion.php`, `src/Lsp/Handler/Definition.php`
- Modify: `src/Lsp/Server.php` — wire the three handlers.
- Test: `tests/Lsp/AstLocatorTest.php`, `tests/Lsp/Handler/HoverTest.php`, `CompletionTest.php`, `DefinitionTest.php`

**Phase 4 — tree-sitter grammar (JS)**
- Create: `tree-sitter-fel/grammar.js`, `package.json`, `queries/highlights.scm`, `queries/folds.scm`, `queries/brackets.scm`, `test/corpus/basics.txt`

**Phase 5 — Zed extension (Rust)**
- Create: `editors/zed-fel/extension.toml`, `Cargo.toml`, `src/lib.rs`, `languages/fel/config.toml`, `languages/fel/highlights.scm`, `languages/fel/outline.scm`

**Phase 6 — manual end-to-end** (no code; install as Zed dev extension, eyeball `examples/*.fel`).

---

## Phase 1 — Structured Parse Errors

### Task 1: ParseError value object

**Files:**
- Create: `src/Parser/ParseError.php`
- Test: `tests/Parser/ParseErrorTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Parser;

use Fel\Parser\ParseError;
use PHPUnit\Framework\TestCase;

final class ParseErrorTest extends TestCase {
    public function test_exposes_fields(): void {
        $e = new ParseError('expected }, got EOF', 3, 5, 1);
        $this->assertSame('expected }, got EOF', $e->message);
        $this->assertSame(3, $e->line);
        $this->assertSame(5, $e->col);
        $this->assertSame(1, $e->length);
    }

    public function test_stringifies_with_line_for_backcompat(): void {
        $e = new ParseError('boom', 7, 2, 1);
        $this->assertSame('boom (line 7)', (string) $e);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Parser/ParseErrorTest.php`
Expected: FAIL — class `Fel\Parser\ParseError` not found.

- [ ] **Step 3: Write minimal implementation**

```php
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
```

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Parser/ParseErrorTest.php`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Parser/ParseError.php tests/Parser/ParseErrorTest.php
git commit -m "feat(parser): add structured ParseError value object"
```

### Task 2: Parser collects ParseError objects

**Files:**
- Modify: `src/Parser/Parser.php` (error sites at lines ~207, ~324, ~340, ~349, ~557; `errors()` at ~88)
- Test: `tests/Parser/ParseErrorPositionTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Parser;

use Fel\Parser\{ParserFactory, ParseError};
use PHPUnit\Framework\TestCase;

final class ParseErrorPositionTest extends TestCase {
    public function test_errors_are_parseerror_objects_with_position(): void {
        // missing right brace -> expectPeek fails on EOF
        $parser = ParserFactory::fromSource("let x = {1: 2;");
        $parser->parseProgram();
        $errors = $parser->errors();

        $this->assertNotEmpty($errors);
        $this->assertInstanceOf(ParseError::class, $errors[0]);
        $this->assertGreaterThanOrEqual(1, $errors[0]->line);
        $this->assertGreaterThanOrEqual(1, $errors[0]->col);
    }

    public function test_no_prefix_parse_fn_reports_position(): void {
        $parser = ParserFactory::fromSource("let x = ;");
        $parser->parseProgram();
        $errors = $parser->errors();
        $this->assertInstanceOf(ParseError::class, $errors[0]);
        $this->assertSame(1, $errors[0]->line);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Parser/ParseErrorPositionTest.php`
Expected: FAIL — errors are strings, `assertInstanceOf(ParseError::class, ...)` fails.

- [ ] **Step 3: Add the `addError` helper and use it at every error site**

In `src/Parser/Parser.php`, add the import alongside the existing `use Fel\Ast\...` block:

```php
use Fel\Parser\ParseError;
```

Add this private helper next to `expectPeek` (near line 555):

```php
private function addError(string $message, Token $at): void {
    $this->errors[] = new ParseError(
        $message,
        $at->line,
        max(1, $at->col),
        max(1, strlen($at->literal)),
    );
}
```

Replace `expectPeek` (line ~557) error line:

```php
private function expectPeek(TokenType $t): bool {
    if ($this->stream->peekIs($t)) {
        $this->stream->next();
        return true;
    }
    $peek = $this->stream->peek();
    $this->addError("expected {$t->value}, got {$peek->type->value}", $peek);
    return false;
}
```

Replace the struct-literal error (line ~207):

```php
$cur = $this->stream->cur();
$this->addError("struct literal requires a type name", $cur);
```

Replace the no-prefix-parse-fn error (line ~324):

```php
$cur = $this->stream->cur();
$this->addError("no prefix parse function for {$cur->type->value} found", $cur);
```

Replace the integer parse error (line ~340), using the token being parsed:

```php
$this->addError("could not parse {$tok->literal} as integer", $tok);
```

Replace the float parse error (line ~349):

```php
$this->addError("could not parse {$tok->literal} as float", $tok);
```

> Note: at lines 340/349 the local `$tok` is the integer/float token already in scope (it is read just above each error). If the variable has a different name there, use whichever local holds the current token.

- [ ] **Step 4: Run the new test + the full suite to verify nothing broke**

Run: `./vendor/bin/phpunit tests/Parser/ParseErrorPositionTest.php`
Expected: PASS (2 tests).

Run: `./vendor/bin/phpunit`
Expected: PASS — entire existing suite still green. (`ParseError::__toString` keeps any string-consuming code working.)

- [ ] **Step 5: Commit**

```bash
git add src/Parser/Parser.php tests/Parser/ParseErrorPositionTest.php
git commit -m "feat(parser): collect structured ParseError with token positions"
```

---

## Phase 2 — LSP Core

### Task 3: Position conversion

**Files:**
- Create: `src/Lsp/Position.php`
- Test: `tests/Lsp/PositionTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\Position;
use PHPUnit\Framework\TestCase;

final class PositionTest extends TestCase {
    public function test_offset_to_line_char_zero_based(): void {
        $text = "ab\ncde\nf";
        // offset 0 -> line0 char0
        $this->assertSame([0, 0], Position::offsetToLineChar($text, 0));
        // offset 4 -> 'd' on line1 char1
        $this->assertSame([1, 1], Position::offsetToLineChar($text, 4));
    }

    public function test_one_based_line_col_to_lsp_position(): void {
        // lexer is 1-based line, 1-based col -> LSP 0-based both
        $this->assertSame(['line' => 0, 'character' => 0], Position::fromLexer(1, 1));
        $this->assertSame(['line' => 2, 'character' => 4], Position::fromLexer(3, 5));
    }

    public function test_lsp_position_to_offset(): void {
        $text = "ab\ncde\nf";
        $this->assertSame(4, Position::lineCharToOffset($text, 1, 1));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/PositionTest.php`
Expected: FAIL — `Fel\Lsp\Position` not found.

- [ ] **Step 3: Write minimal implementation**

```php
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
```

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/PositionTest.php`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/Position.php tests/Lsp/PositionTest.php
git commit -m "feat(lsp): add Position offset/line-char conversion util"
```

### Task 4: Diagnostics

**Files:**
- Create: `src/Lsp/Diagnostics.php`
- Test: `tests/Lsp/DiagnosticsTest.php`

- [ ] **Step 1: Write the failing test**

```php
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/DiagnosticsTest.php`
Expected: FAIL — `Fel\Lsp\Diagnostics` not found.

- [ ] **Step 3: Write minimal implementation**

```php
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
```

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/DiagnosticsTest.php`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/Diagnostics.php tests/Lsp/DiagnosticsTest.php
git commit -m "feat(lsp): add Diagnostics converting parse errors to LSP ranges"
```

### Task 5: JSON-RPC framing

**Files:**
- Create: `src/Lsp/JsonRpc.php`
- Test: `tests/Lsp/JsonRpcTest.php`

- [ ] **Step 1: Write the failing test**

```php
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/JsonRpcTest.php`
Expected: FAIL — `Fel\Lsp\JsonRpc` not found.

- [ ] **Step 3: Write minimal implementation**

```php
<?php
declare(strict_types=1);
namespace Fel\Lsp;

final class JsonRpc {
    public static function encode(array $message): string {
        $json = json_encode($message, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
        return "Content-Length: " . strlen($json) . "\r\n\r\n" . $json;
    }

    /**
     * Read one framed message from a stream. Returns the decoded array,
     * or null at EOF.
     * @param resource $stream
     */
    public static function readMessage($stream): ?array {
        $contentLength = null;

        // read headers line by line until blank line
        while (($line = fgets($stream)) !== false) {
            $line = rtrim($line, "\r\n");
            if ($line === '') {
                break; // end of headers
            }
            if (stripos($line, 'Content-Length:') === 0) {
                $contentLength = (int) trim(substr($line, strlen('Content-Length:')));
            }
        }

        if ($contentLength === null) {
            return null; // EOF or no header
        }

        $body = '';
        while (strlen($body) < $contentLength) {
            $chunk = fread($stream, $contentLength - strlen($body));
            if ($chunk === '' || $chunk === false) {
                break;
            }
            $body .= $chunk;
        }

        $decoded = json_decode($body, true);
        return is_array($decoded) ? $decoded : null;
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/JsonRpcTest.php`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/JsonRpc.php tests/Lsp/JsonRpcTest.php
git commit -m "feat(lsp): add JSON-RPC frame encode/decode over streams"
```

### Task 6: DocumentStore

**Files:**
- Create: `src/Lsp/DocumentStore.php`
- Test: `tests/Lsp/DocumentStoreTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\DocumentStore;
use Fel\Ast\Node\Program;
use PHPUnit\Framework\TestCase;

final class DocumentStoreTest extends TestCase {
    public function test_open_stores_text_and_parses_ast(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $this->assertSame("let x = 1;", $store->text('file:///a.fel'));
        $this->assertInstanceOf(Program::class, $store->ast('file:///a.fel'));
    }

    public function test_update_replaces_text(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $store->update('file:///a.fel', "let y = 2;");
        $this->assertSame("let y = 2;", $store->text('file:///a.fel'));
    }

    public function test_keeps_last_good_ast_on_parse_failure(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $good = $store->ast('file:///a.fel');
        $store->update('file:///a.fel', "let x = ;"); // broken
        $this->assertSame($good, $store->lastGoodAst('file:///a.fel'));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/DocumentStoreTest.php`
Expected: FAIL — `Fel\Lsp\DocumentStore` not found.

- [ ] **Step 3: Write minimal implementation**

```php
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
```

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/DocumentStoreTest.php`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/DocumentStore.php tests/Lsp/DocumentStoreTest.php
git commit -m "feat(lsp): add DocumentStore caching text + AST + last-good AST"
```

### Task 7: Server loop + initialize/didOpen/didChange

**Files:**
- Create: `src/Lsp/Server.php`
- Create: `bin/fel-lsp`
- Test: `tests/Lsp/ServerTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\{Server, JsonRpc};
use PHPUnit\Framework\TestCase;

final class ServerTest extends TestCase {
    /** Feed framed messages through in-memory streams, collect responses. */
    private function run(array $messages): array {
        $in  = fopen('php://memory', 'r+');
        $out = fopen('php://memory', 'r+');
        foreach ($messages as $m) {
            fwrite($in, JsonRpc::encode($m));
        }
        rewind($in);

        (new Server($in, $out))->run();

        rewind($out);
        $responses = [];
        while (($msg = JsonRpc::readMessage($out)) !== null) {
            $responses[] = $msg;
        }
        return $responses;
    }

    public function test_initialize_advertises_capabilities(): void {
        $resp = $this->run([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
        ]);
        $caps = $resp[0]['result']['capabilities'];
        $this->assertArrayHasKey('hoverProvider', $caps);
        $this->assertArrayHasKey('completionProvider', $caps);
        $this->assertArrayHasKey('definitionProvider', $caps);
        $this->assertSame(1, $caps['textDocumentSync']); // full sync
    }

    public function test_didopen_publishes_diagnostics_for_broken_source(): void {
        $resp = $this->run([
            ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'initialize', 'params' => []],
            ['jsonrpc' => '2.0', 'method' => 'textDocument/didOpen', 'params' => [
                'textDocument' => ['uri' => 'file:///a.fel', 'text' => "let x = ;"],
            ]],
        ]);
        $diag = array_values(array_filter(
            $resp,
            fn($m) => ($m['method'] ?? '') === 'textDocument/publishDiagnostics'
        ));
        $this->assertNotEmpty($diag);
        $this->assertNotEmpty($diag[0]['params']['diagnostics']);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/ServerTest.php`
Expected: FAIL — `Fel\Lsp\Server` not found.

- [ ] **Step 3: Write minimal implementation**

`src/Lsp/Server.php`:

```php
<?php
declare(strict_types=1);
namespace Fel\Lsp;

final class Server {
    private DocumentStore $docs;
    private Diagnostics $diagnostics;
    private bool $running = true;

    /**
     * @param resource $in
     * @param resource $out
     */
    public function __construct(
        private $in,
        private $out,
    ) {
        $this->docs = new DocumentStore();
        $this->diagnostics = new Diagnostics();
    }

    public function run(): void {
        while ($this->running) {
            $msg = JsonRpc::readMessage($this->in);
            if ($msg === null) {
                break; // EOF
            }
            $this->dispatch($msg);
        }
    }

    private function dispatch(array $msg): void {
        $method = $msg['method'] ?? null;
        $id     = $msg['id'] ?? null;
        $params = $msg['params'] ?? [];

        switch ($method) {
            case 'initialize':
                $this->reply($id, [
                    'capabilities' => [
                        'textDocumentSync'   => 1, // full
                        'hoverProvider'      => true,
                        'definitionProvider' => true,
                        'completionProvider' => ['triggerCharacters' => ['.']],
                    ],
                ]);
                break;

            case 'initialized':
                break; // notification, no reply

            case 'textDocument/didOpen':
                $td = $params['textDocument'];
                $this->docs->open($td['uri'], $td['text']);
                $this->publishDiagnostics($td['uri']);
                break;

            case 'textDocument/didChange':
                $uri  = $params['textDocument']['uri'];
                $text = $params['contentChanges'][0]['text'] ?? '';
                $this->docs->update($uri, $text);
                $this->publishDiagnostics($uri);
                break;

            case 'textDocument/didClose':
                $this->docs->close($params['textDocument']['uri']);
                break;

            case 'shutdown':
                $this->reply($id, null);
                break;

            case 'exit':
                $this->running = false;
                break;

            default:
                if ($id !== null) {
                    // request we don't handle -> MethodNotFound
                    $this->send([
                        'jsonrpc' => '2.0',
                        'id'      => $id,
                        'error'   => ['code' => -32601, 'message' => "Method not found: {$method}"],
                    ]);
                }
        }
    }

    private function publishDiagnostics(string $uri): void {
        $text = $this->docs->text($uri) ?? '';
        $this->send([
            'jsonrpc' => '2.0',
            'method'  => 'textDocument/publishDiagnostics',
            'params'  => [
                'uri'         => $uri,
                'diagnostics' => $this->diagnostics->analyze($text),
            ],
        ]);
    }

    private function reply($id, $result): void {
        $this->send(['jsonrpc' => '2.0', 'id' => $id, 'result' => $result]);
    }

    private function send(array $message): void {
        fwrite($this->out, JsonRpc::encode($message));
    }
}
```

`bin/fel-lsp` (executable):

```php
#!/usr/bin/env php
<?php
declare(strict_types=1);

require __DIR__ . '/../vendor/autoload.php';

use Fel\Lsp\Server;

$server = new Server(STDIN, STDOUT);
$server->run();
```

- [ ] **Step 4: Run test + make entrypoint executable**

Run: `./vendor/bin/phpunit tests/Lsp/ServerTest.php`
Expected: PASS (2 tests).

Run: `chmod +x bin/fel-lsp`
Expected: no output.

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/Server.php bin/fel-lsp tests/Lsp/ServerTest.php
git commit -m "feat(lsp): add JSON-RPC server loop with diagnostics over didOpen/didChange"
```

---

## Phase 3 — Feature Handlers

### Task 8: AstLocator — node at position

**Files:**
- Create: `src/Lsp/AstLocator.php`
- Test: `tests/Lsp/AstLocatorTest.php`

The AST has no parent pointers and only a `Token` per node (with 1-based `line`/`col`). `AstLocator` walks the `Program` statements recursively and returns the `Identifier` whose token covers the requested 0-based `{line, character}`. For v1 we only need identifier resolution (enough for hover + definition), so the locator targets `Identifier` nodes via reflection over public properties (the AST nodes expose their children as public readonly props).

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\AstLocator;
use Fel\Parser\ParserFactory;
use Fel\Ast\Node\Identifier;
use PHPUnit\Framework\TestCase;

final class AstLocatorTest extends TestCase {
    private function ast(string $src) {
        return ParserFactory::fromSource($src)->parseProgram();
    }

    public function test_finds_identifier_at_position(): void {
        // "let total = 5;" -> 'total' starts at col 4 (0-based char 4) on line 0
        $program = $this->ast("let total = 5;");
        $node = (new AstLocator())->identifierAt($program, 0, 5);
        $this->assertInstanceOf(Identifier::class, $node);
        $this->assertSame('total', $node->value);
    }

    public function test_returns_null_when_no_identifier(): void {
        $program = $this->ast("let total = 5;");
        $node = (new AstLocator())->identifierAt($program, 0, 0); // on 'let' keyword
        $this->assertNull($node);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/AstLocatorTest.php`
Expected: FAIL — `Fel\Lsp\AstLocator` not found.

- [ ] **Step 3: Write minimal implementation**

```php
<?php
declare(strict_types=1);
namespace Fel\Lsp;

use Fel\Ast\Node\{Program, Identifier};
use Fel\Ast\Node as NodeNs;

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
            if ($child instanceof \Fel\Token\Token) {
                continue;
            }
            if (is_object($child) || is_array($child)) {
                $this->collect($child, $found);
            }
        }
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/AstLocatorTest.php`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/AstLocator.php tests/Lsp/AstLocatorTest.php
git commit -m "feat(lsp): add AstLocator to find identifier at a position"
```

### Task 9: Completion handler

**Files:**
- Create: `src/Lsp/Handler/Completion.php`
- Test: `tests/Lsp/Handler/CompletionTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp\Handler;

use Fel\Lsp\Handler\Completion;
use Fel\Lsp\DocumentStore;
use PHPUnit\Framework\TestCase;

final class CompletionTest extends TestCase {
    public function test_offers_keywords_and_builtins(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $items = (new Completion())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 0, 'character' => 9]],
            $store
        );
        $labels = array_column($items, 'label');
        $this->assertContains('fn', $labels);      // keyword
        $this->assertContains('display', $labels);  // builtin
        $this->assertContains('map', $labels);      // builtin
    }

    public function test_offers_in_scope_let_names(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let total = 1;\nlet other = total;");
        $items = (new Completion())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 1, 'character' => 12]],
            $store
        );
        $labels = array_column($items, 'label');
        $this->assertContains('total', $labels);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/Handler/CompletionTest.php`
Expected: FAIL — `Fel\Lsp\Handler\Completion` not found.

- [ ] **Step 3: Write minimal implementation**

```php
<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, AstLocator};
use Fel\Ast\Node\LetStatement;

final class Completion {
    private const KEYWORDS = [
        'fn', 'let', 'true', 'false', 'if', 'else', 'return', 'while', 'for',
        'in', 'break', 'continue', 'import', 'null', 'try', 'catch', 'throw',
        'match', 'struct', 'interface', 'yield',
    ];

    private const BUILTINS = [
        'display', 'implements', 'len', 'first', 'last', 'rest', 'push', 'type',
        'to_int', 'to_float', 'to_str', 'split', 'join', 'trim', 'upper', 'lower',
        'contains', 'substr', 'pad_left', 'pad_right', 'keys', 'values', 'map',
        'filter', 'reduce', 'range', 'lazy_range', 'count_from', 'take', 'to_array',
        'sqrt', 'pow', 'abs', 'floor', 'ceil', 'round', 'min', 'max', 'log', 'sin',
        'cos', 'tan', 'sort', 'sort_by', 'reverse', 'flatten', 'unique', 'zip',
        'slice', 'concat', 'every', 'some', 'find', 'read_file', 'write_file',
        'readline', 'json_encode', 'json_decode',
    ];

    /** @return list<array{label:string,kind:int}> */
    public function handle(array $params, DocumentStore $docs): array {
        $items = [];
        foreach (self::KEYWORDS as $k) {
            $items[] = ['label' => $k, 'kind' => 14]; // 14 = Keyword
        }
        foreach (self::BUILTINS as $b) {
            $items[] = ['label' => $b, 'kind' => 3];  // 3 = Function
        }

        $uri = $params['textDocument']['uri'];
        $ast = $docs->ast($uri) ?? $docs->lastGoodAst($uri);
        if ($ast !== null) {
            foreach ($this->letNames($ast) as $name) {
                $items[] = ['label' => $name, 'kind' => 6]; // 6 = Variable
            }
        }
        return $items;
    }

    /** @return list<string> */
    private function letNames(object $program): array {
        $names = [];
        $walk = function ($node) use (&$walk, &$names): void {
            if ($node instanceof LetStatement) {
                $names[] = $node->name->value;
            }
            if (is_array($node)) {
                foreach ($node as $n) { $walk($n); }
                return;
            }
            if (!is_object($node)) { return; }
            $ref = new \ReflectionObject($node);
            foreach ($ref->getProperties(\ReflectionProperty::IS_PUBLIC) as $p) {
                $v = $p->getValue($node);
                if ($v instanceof \Fel\Token\Token) { continue; }
                if (is_object($v) || is_array($v)) { $walk($v); }
            }
        };
        $walk($program);
        return array_values(array_unique($names));
    }
}
```

> Note: `LetStatement` exposes the bound name as `->name` (an `Identifier` with `->value`). Confirm this property name by opening `src/Ast/Node/LetStatement.php`; if it differs (e.g. `->identifier`), adjust both the `letNames()` access and the Definition handler in Task 11.

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/Handler/CompletionTest.php`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/Handler/Completion.php tests/Lsp/Handler/CompletionTest.php
git commit -m "feat(lsp): add Completion handler (keywords + builtins + let names)"
```

### Task 10: Hover handler

**Files:**
- Create: `src/Lsp/Handler/Hover.php`
- Test: `tests/Lsp/Handler/HoverTest.php`

- [ ] **Step 1: Write the failing test**

```php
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
        // 'map' starts at char 8 on line 0
        $res = (new Hover())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 0, 'character' => 9]],
            $store
        );
        $this->assertNotNull($res);
        $this->assertStringContainsString('builtin', strtolower($res['contents']['value']));
        $this->assertStringContainsString('map', $res['contents']['value']);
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/Handler/HoverTest.php`
Expected: FAIL — `Fel\Lsp\Handler\Hover` not found.

- [ ] **Step 3: Write minimal implementation**

```php
<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, AstLocator};

final class Hover {
    private const BUILTINS = [
        'display' => 'display(value) — print a value',
        'len' => 'len(collection) — length of array/string/hash',
        'map' => 'map(array, fn) — apply fn to each element',
        'filter' => 'filter(array, fn) — keep elements where fn is true',
        'reduce' => 'reduce(array, fn, start) — fold to a single value',
        'push' => 'push(array, value) — array with value appended',
        'to_str' => 'to_str(value) — string representation',
        'range' => 'range(start, end) — array of integers',
        // (extend as desired; unknown builtins fall back to a generic label)
    ];

    public function handle(array $params, DocumentStore $docs): ?array {
        $uri  = $params['textDocument']['uri'];
        $line = $params['position']['line'];
        $char = $params['position']['character'];

        $ast = $docs->ast($uri) ?? $docs->lastGoodAst($uri);
        if ($ast === null) {
            return null;
        }
        $id = (new AstLocator())->identifierAt($ast, $line, $char);
        if ($id === null) {
            return null;
        }

        $name = $id->value;
        $doc  = self::BUILTINS[$name]
            ?? (in_array($name, Completion::builtinNames(), true)
                ? "builtin: {$name}"
                : "identifier: {$name}");

        return [
            'contents' => ['kind' => 'markdown', 'value' => "**{$name}**\n\n{$doc}"],
        ];
    }
}
```

> This references `Completion::builtinNames()`. Add a tiny public accessor to `Completion` so the builtin list lives in one place:
>
> ```php
> /** @return list<string> */
> public static function builtinNames(): array { return self::BUILTINS; }
> ```
>
> Add that method to `src/Lsp/Handler/Completion.php`. Then the Hover test phrase "builtin" appears either via the curated map (`map(array, fn)...` — does not contain the word "builtin") OR the generic branch. To make the assertion pass deterministically for `map`, ensure the curated entry text includes the word: change the `map` entry to `'builtin map(array, fn) — apply fn to each element'`.

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/Handler/HoverTest.php`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/Handler/Hover.php src/Lsp/Handler/Completion.php tests/Lsp/Handler/HoverTest.php
git commit -m "feat(lsp): add Hover handler for builtins and identifiers"
```

### Task 11: Definition handler

**Files:**
- Create: `src/Lsp/Handler/Definition.php`
- Test: `tests/Lsp/Handler/DefinitionTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp\Handler;

use Fel\Lsp\Handler\Definition;
use Fel\Lsp\DocumentStore;
use PHPUnit\Framework\TestCase;

final class DefinitionTest extends TestCase {
    public function test_jumps_to_let_declaration(): void {
        $src = "let total = 5;\nlet other = total;";
        $store = new DocumentStore();
        $store->open('file:///a.fel', $src);
        // usage of 'total' on line 1 at char 12
        $res = (new Definition())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 1, 'character' => 13]],
            $store
        );
        $this->assertNotNull($res);
        $this->assertSame('file:///a.fel', $res['uri']);
        $this->assertSame(0, $res['range']['start']['line']); // declaration on line 0
    }

    public function test_unknown_identifier_returns_null(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let other = missing;");
        $res = (new Definition())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 0, 'character' => 13]],
            $store
        );
        $this->assertNull($res);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/Handler/DefinitionTest.php`
Expected: FAIL — `Fel\Lsp\Handler\Definition` not found.

- [ ] **Step 3: Write minimal implementation**

```php
<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, AstLocator, Position};
use Fel\Ast\Node\{LetStatement, FunctionLiteral, StructDefinition};

final class Definition {
    public function handle(array $params, DocumentStore $docs): ?array {
        $uri  = $params['textDocument']['uri'];
        $line = $params['position']['line'];
        $char = $params['position']['character'];

        $ast = $docs->ast($uri) ?? $docs->lastGoodAst($uri);
        if ($ast === null) {
            return null;
        }

        $locator = new AstLocator();
        $id = $locator->identifierAt($ast, $line, $char);
        if ($id === null) {
            return null;
        }

        // find the declaring let-statement whose name matches
        foreach ($this->declarations($ast) as $decl) {
            if ($decl['name'] === $id->value) {
                $tok   = $decl['token'];
                $start = Position::fromLexer($tok->line, $tok->col);
                $end   = ['line' => $start['line'], 'character' => $start['character'] + strlen($decl['name'])];
                return ['uri' => $uri, 'range' => ['start' => $start, 'end' => $end]];
            }
        }
        return null;
    }

    /** @return list<array{name:string,token:\Fel\Token\Token}> */
    private function declarations(object $program): array {
        $decls = [];
        $walk = function ($node) use (&$walk, &$decls): void {
            if ($node instanceof LetStatement) {
                $decls[] = ['name' => $node->name->value, 'token' => $node->name->token];
            }
            if ($node instanceof StructDefinition) {
                $decls[] = ['name' => $node->name->value, 'token' => $node->name->token];
            }
            if (is_array($node)) {
                foreach ($node as $n) { $walk($n); }
                return;
            }
            if (!is_object($node)) { return; }
            $ref = new \ReflectionObject($node);
            foreach ($ref->getProperties(\ReflectionProperty::IS_PUBLIC) as $p) {
                $v = $p->getValue($node);
                if ($v instanceof \Fel\Token\Token) { continue; }
                if (is_object($v) || is_array($v)) { $walk($v); }
            }
        };
        $walk($program);
        return $decls;
    }
}
```

> Confirm `LetStatement->name` and `StructDefinition->name` are `Identifier` nodes (with `->value` and `->token`). Open `src/Ast/Node/LetStatement.php` and `src/Ast/Node/StructDefinition.php`; adjust property names if they differ. If `StructDefinition` stores the name as a plain string, use the statement's own `->token` for the range and the string for `name`.

- [ ] **Step 4: Run test to verify it passes**

Run: `./vendor/bin/phpunit tests/Lsp/Handler/DefinitionTest.php`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/Handler/Definition.php tests/Lsp/Handler/DefinitionTest.php
git commit -m "feat(lsp): add go-to-definition handler for let/struct declarations"
```

### Task 12: Wire handlers into Server

**Files:**
- Modify: `src/Lsp/Server.php`
- Test: `tests/Lsp/ServerHandlersTest.php`

- [ ] **Step 1: Write the failing test**

```php
<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\{Server, JsonRpc};
use PHPUnit\Framework\TestCase;

final class ServerHandlersTest extends TestCase {
    private function run(array $messages): array {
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
        $resp = $this->run([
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
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `./vendor/bin/phpunit tests/Lsp/ServerHandlersTest.php`
Expected: FAIL — completion request hits the `default` branch, returns a `MethodNotFound` error (no `result`), so `array_column(null, ...)` / missing `result` fails.

- [ ] **Step 3: Add handler cases to `dispatch()` in `src/Lsp/Server.php`**

Add these `case` blocks before the `default:` case:

```php
            case 'textDocument/hover':
                $this->reply($id, (new \Fel\Lsp\Handler\Hover())->handle($params, $this->docs));
                break;

            case 'textDocument/completion':
                $this->reply($id, (new \Fel\Lsp\Handler\Completion())->handle($params, $this->docs));
                break;

            case 'textDocument/definition':
                $this->reply($id, (new \Fel\Lsp\Handler\Definition())->handle($params, $this->docs));
                break;
```

- [ ] **Step 4: Run the new test + full suite**

Run: `./vendor/bin/phpunit tests/Lsp/ServerHandlersTest.php`
Expected: PASS.

Run: `./vendor/bin/phpunit`
Expected: PASS — whole suite green.

- [ ] **Step 5: Commit**

```bash
git add src/Lsp/Server.php tests/Lsp/ServerHandlersTest.php
git commit -m "feat(lsp): wire hover/completion/definition handlers into server"
```

---

## Phase 4 — tree-sitter Grammar

> Install the CLI first: `npx tree-sitter-cli@latest --version` (or `npm i -g tree-sitter-cli`). All commands below use `npx tree-sitter-cli`.

### Task 13: Grammar scaffold + minimal `let`/`fn` parse

**Files:**
- Create: `tree-sitter-fel/package.json`, `tree-sitter-fel/grammar.js`, `tree-sitter-fel/test/corpus/basics.txt`

- [ ] **Step 1: Write the failing corpus test**

`tree-sitter-fel/test/corpus/basics.txt`:

```
==================
let binding
==================

let x = 1;

---

(source_file
  (let_statement
    (identifier)
    (integer)))

==================
function literal
==================

let f = fn(a, b) { a + b };

---

(source_file
  (let_statement
    (identifier)
    (function_literal
      (parameters (identifier) (identifier))
      (block
        (binary_expression (identifier) (identifier))))))
```

- [ ] **Step 2: Create scaffold and run test to verify it fails**

`tree-sitter-fel/package.json`:

```json
{
  "name": "tree-sitter-fel",
  "version": "0.1.0",
  "description": "FEL grammar for tree-sitter",
  "main": "bindings/node",
  "devDependencies": { "tree-sitter-cli": "^0.22.0" },
  "tree-sitter": [{ "scope": "source.fel", "file-types": ["fel"] }]
}
```

Run: `cd tree-sitter-fel && npx tree-sitter-cli generate && npx tree-sitter-cli test`
Expected: FAIL — no `grammar.js` yet (generate errors).

- [ ] **Step 3: Write minimal `grammar.js`**

```js
module.exports = grammar({
  name: 'fel',

  extras: $ => [/\s/, $.comment],

  rules: {
    source_file: $ => repeat($._statement),

    _statement: $ => choice(
      $.let_statement,
      $.expression_statement,
    ),

    let_statement: $ => seq(
      'let', $.identifier, '=', $._expression, optional(';')
    ),

    expression_statement: $ => seq($._expression, optional(';')),

    _expression: $ => choice(
      $.identifier,
      $.integer,
      $.float,
      $.string,
      $.boolean,
      $.function_literal,
      $.call_expression,
      $.binary_expression,
    ),

    function_literal: $ => seq(
      'fn', $.parameters, $.block
    ),

    parameters: $ => seq(
      '(', optional(seq($.identifier, repeat(seq(',', $.identifier)))), ')'
    ),

    block: $ => seq('{', repeat($._statement), '}'),

    call_expression: $ => prec(10, seq(
      field('function', $._expression),
      '(',
      optional(seq($._expression, repeat(seq(',', $._expression)))),
      ')'
    )),

    binary_expression: $ => {
      const table = [
        ['||', 1], ['&&', 2],
        ['==', 3], ['!=', 3], ['<', 4], ['>', 4], ['<=', 4], ['>=', 4],
        ['+', 5], ['-', 5], ['*', 6], ['/', 6], ['%', 6],
      ];
      return choice(...table.map(([op, p]) =>
        prec.left(p, seq($._expression, op, $._expression))
      ));
    },

    identifier: $ => /[a-zA-Z_][a-zA-Z0-9_]*/,
    integer: $ => /\d+/,
    float: $ => /\d+\.\d+/,
    string: $ => /"[^"]*"/,
    boolean: $ => choice('true', 'false'),
    comment: $ => token(seq('//', /.*/)),
  }
});
```

- [ ] **Step 4: Generate and run corpus tests**

Run: `cd tree-sitter-fel && npx tree-sitter-cli generate && npx tree-sitter-cli test`
Expected: PASS — both corpus cases (`let binding`, `function literal`) green. If `_expression`/`call_expression` precedence conflicts arise, the CLI prints the conflict; resolve with the `prec` values shown (call > binary).

- [ ] **Step 5: Commit**

```bash
git add tree-sitter-fel/grammar.js tree-sitter-fel/package.json tree-sitter-fel/test/corpus/basics.txt
git commit -m "feat(grammar): tree-sitter-fel scaffold parsing let/fn/calls/binops"
```

### Task 14: Extend grammar to full surface + queries

**Files:**
- Modify: `tree-sitter-fel/grammar.js`
- Create: `tree-sitter-fel/queries/highlights.scm`, `folds.scm`, `brackets.scm`
- Modify: `tree-sitter-fel/test/corpus/basics.txt` (add cases)

- [ ] **Step 1: Add corpus cases for the remaining constructs**

Append to `test/corpus/basics.txt` cases for: `if/else`, `while`, `for ... in`, `struct` def, method `fn (p Point) name() {...}`, `interface`, array `[1,2]`, hash `{a: 1}`, struct literal `Point{x: 1}`, index `a[0]`, member `a.b`, `match`, `try/catch`, `throw`, `return`, `import "x"`, `yield`, compound assign `x += 1`, prefix `-x`/`!b`. One block per construct, each with its expected S-expression tree. (Write the expected tree by running `npx tree-sitter-cli parse <snippet.fel>` after adding the rule, then paste the emitted tree.)

- [ ] **Step 2: Run to verify new cases fail**

Run: `cd tree-sitter-fel && npx tree-sitter-cli test`
Expected: FAIL — new constructs unparsed.

- [ ] **Step 3: Extend `grammar.js`**

Add rules for every construct above. Key shapes:

```js
    // add to _statement choice:
    $.return_statement, $.import_statement, $.struct_definition,
    $.interface_definition, $.method_definition, $.assign_statement,

    return_statement: $ => seq('return', optional($._expression), optional(';')),
    import_statement: $ => seq('import', $.string, optional(';')),
    assign_statement: $ => seq($.identifier,
      choice('=', '+=', '-=', '*=', '/=', '%='), $._expression, optional(';')),

    struct_definition: $ => seq('struct', $.identifier, '{',
      optional(seq($.identifier, repeat(seq(',', $.identifier)))), '}'),

    interface_definition: $ => seq('interface', $.identifier, '{',
      optional(seq($.identifier, repeat(seq(',', $.identifier)))), '}'),

    method_definition: $ => seq('fn', '(', $.identifier, $.identifier, ')',
      $.identifier, $.parameters, $.block),

    // add to _expression choice:
    $.if_expression, $.while_expression, $.for_in_expression, $.match_expression,
    $.try_expression, $.throw_expression, $.yield_expression,
    $.array, $.hash, $.struct_literal, $.index_expression, $.member_expression,
    $.unary_expression,

    if_expression: $ => seq('if', $._expression, $.block,
      optional(seq('else', choice($.block, $.if_expression)))),
    while_expression: $ => seq('while', $._expression, $.block),
    for_in_expression: $ => seq('for', $.identifier, 'in', $._expression, $.block),
    match_expression: $ => seq('match', $._expression, '{', repeat($.match_arm), '}'),
    match_arm: $ => seq($._expression, '=>', $._expression, optional(',')),
    try_expression: $ => seq('try', $.block, 'catch', $.identifier, $.block),
    throw_expression: $ => seq('throw', $._expression),
    yield_expression: $ => prec.right(seq('yield', optional($._expression))),

    array: $ => seq('[', optional(seq($._expression, repeat(seq(',', $._expression)))), ']'),
    hash: $ => seq('{', optional(seq($.pair, repeat(seq(',', $.pair)))), '}'),
    pair: $ => seq($._expression, ':', $._expression),
    struct_literal: $ => prec(11, seq($.identifier, '{',
      optional(seq($.pair, repeat(seq(',', $.pair)))), '}')),
    index_expression: $ => prec(10, seq($._expression, '[', $._expression, ']')),
    member_expression: $ => prec(10, seq($._expression, '.', $.identifier)),
    unary_expression: $ => prec(7, seq(choice('-', '!'), $._expression)),
```

> Conflicts between `hash` and `block` (both `{...}`), and between `struct_literal` and `hash`, are expected. Resolve via `conflicts: $ => [[$.hash, $.block]]` at the grammar top level and the `prec` values above. Run `generate` and read the conflict report; the CLI names exactly which rules collide.

- [ ] **Step 4: Generate, run corpus, then write queries**

Run: `cd tree-sitter-fel && npx tree-sitter-cli generate && npx tree-sitter-cli test`
Expected: PASS — all corpus cases.

`tree-sitter-fel/queries/highlights.scm`:

```scheme
; keywords
["let" "fn" "if" "else" "return" "while" "for" "in" "break" "continue"
 "import" "try" "catch" "throw" "match" "struct" "interface" "yield"] @keyword

; literals
(integer) @number
(float) @number
(string) @string
(boolean) @constant.builtin
(comment) @comment

; identifiers
(identifier) @variable
(call_expression function: (identifier) @function)
(struct_definition (identifier) @type)
(interface_definition (identifier) @type)

; operators
["+" "-" "*" "/" "%" "==" "!=" "<" ">" "<=" ">=" "&&" "||" "=" "=>"] @operator
```

`tree-sitter-fel/queries/folds.scm`:

```scheme
(block) @fold
(array) @fold
(hash) @fold
```

`tree-sitter-fel/queries/brackets.scm`:

```scheme
("(" @open ")" @close)
("[" @open "]" @close)
("{" @open "}" @close)
```

- [ ] **Step 5: Commit**

```bash
git add tree-sitter-fel/
git commit -m "feat(grammar): full FEL surface + highlight/fold/bracket queries"
```

---

## Phase 5 — Zed Extension

### Task 15: Zed extension wiring

**Files:**
- Create: `editors/zed-fel/extension.toml`, `Cargo.toml`, `src/lib.rs`, `languages/fel/config.toml`, `languages/fel/highlights.scm`, `languages/fel/outline.scm`

- [ ] **Step 1: Create `extension.toml`**

```toml
id = "fel"
name = "FEL"
version = "0.1.0"
schema_version = 1
authors = ["FEL"]
description = "FEL language support: highlighting, outline, and LSP."

[grammars.fel]
repository = "https://example.invalid/tree-sitter-fel"
commit = "0000000000000000000000000000000000000000"

[language_servers.fel-lsp]
name = "FEL Language Server"
languages = ["FEL"]
```

> The `[grammars.fel]` repository/commit point at where `tree-sitter-fel` is published. For local dev, Zed can load a path-based grammar; keep the placeholder until the grammar repo exists, and use the dev-extension flow in Phase 6 which compiles the local grammar.

- [ ] **Step 2: Create `Cargo.toml`**

```toml
[package]
name = "zed_fel"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]

[dependencies]
zed_extension_api = "0.1.0"
```

- [ ] **Step 3: Create `src/lib.rs`**

```rust
use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct FelExtension;

impl zed::Extension for FelExtension {
    fn new() -> Self {
        FelExtension
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        // locate the project's PHP server entrypoint
        let php = worktree
            .which("php")
            .ok_or_else(|| "php not found on PATH".to_string())?;
        let root = worktree.root_path();
        let server = format!("{root}/bin/fel-lsp");

        Ok(Command {
            command: php,
            args: vec![server],
            env: vec![],
        })
    }
}

zed::register_extension!(FelExtension);
```

- [ ] **Step 4: Create language config + queries**

`languages/fel/config.toml`:

```toml
name = "FEL"
grammar = "fel"
path_suffixes = ["fel"]
line_comments = ["// "]
brackets = [
  { start = "{", end = "}", close = true, newline = true },
  { start = "[", end = "]", close = true, newline = false },
  { start = "(", end = ")", close = true, newline = false },
  { start = "\"", end = "\"", close = true, newline = false },
]
```

`languages/fel/highlights.scm`: copy the contents of `tree-sitter-fel/queries/highlights.scm` (Task 14).

`languages/fel/outline.scm`:

```scheme
(let_statement (identifier) @name) @item
(struct_definition (identifier) @name) @item
(interface_definition (identifier) @name) @item
(method_definition (identifier) @name) @item
```

- [ ] **Step 5: Build to verify it compiles, then commit**

Run: `cd editors/zed-fel && cargo build --release --target wasm32-wasi 2>&1 | tail -5`
Expected: builds (after `rustup target add wasm32-wasi` if the target is missing). If the `zed_extension_api` version differs, pin to the latest published version the build reports.

```bash
git add editors/zed-fel/
git commit -m "feat(zed): FEL extension wiring grammar + PHP language server"
```

---

## Phase 6 — Manual End-to-End

### Task 16: Install as Zed dev extension and verify

- [ ] **Step 1:** In Zed: command palette → `zed: install dev extension` → select `editors/zed-fel/`. Zed compiles the grammar + WASM.
- [ ] **Step 2:** Open `examples/13_structs.fel`. Verify: keywords/strings/numbers/comments are colored; outline panel lists `struct Point`, methods, `let p`.
- [ ] **Step 3:** Break a line (`let p = Point{x: 3, y: 4`  — drop the `}`). Verify a red squiggle appears with the parse error message.
- [ ] **Step 4:** Type `dis` on a new line. Verify `display` appears in the completion dropdown. Type `.` after a value and confirm completion triggers.
- [ ] **Step 5:** Hover `map` in `examples/04_higher_order.fel`. Verify a tooltip with the builtin description.
- [ ] **Step 6:** Ctrl/Cmd-click a usage of `double` in `examples/04_higher_order.fel`. Verify the cursor jumps to its `let double = fn...` declaration.
- [ ] **Step 7:** Document the install steps in `editors/zed-fel/README.md` (dev-install + that the LSP requires `php` on PATH and `composer install` run in the repo). Commit.

```bash
git add editors/zed-fel/README.md
git commit -m "docs(zed): add FEL extension install + usage README"
```

---

## Notes for the implementer

- **Run PHP tests after every PHP task:** `./vendor/bin/phpunit`. The whole suite must stay green; Phase 1's `__toString` keeps existing string-based error consumers working.
- **AST property names:** Tasks 9–11 assume `LetStatement->name` and `StructDefinition->name` are `Identifier` nodes (`->value`, `->token`). Verify against `src/Ast/Node/*.php` before writing the handlers; adjust the property access if names differ. This is the single most likely source of a mismatch.
- **Grammar expected trees:** Don't hand-guess S-expressions for Task 14. Add the rule, run `npx tree-sitter-cli parse snippet.fel`, paste the emitted tree into the corpus, then run `test`.
- **Single-document scope:** `import` resolution and cross-file definition are out of scope for v1 (see spec). Definition only resolves within the open file.
