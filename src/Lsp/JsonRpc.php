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
