# WhatsRust HTTP API

The `serve` command exposes one WhatsApp session at `http://127.0.0.1:8765` by default. Run it in a terminal for initial pairing. Pass `--port` to change the port, or `--port 0` to request an available port and read the bound address from stderr. Use `--bind <ip>` to select the listen address. [Docker port mapping](docker.md#serve-the-http-api)

## Start the server

Choose the block for your shell. Each generates a random 256-bit token for local access.

**PowerShell**

```powershell
$tokenBytes = New-Object byte[] 32
$tokenRng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
$tokenRng.GetBytes($tokenBytes)
$tokenRng.Dispose()
$env:WHATSRUST_API_TOKEN = [BitConverter]::ToString($tokenBytes).Replace('-', '').ToLowerInvariant()
cargo run --locked -- serve
```

**Bash**

```bash
export WHATSRUST_API_TOKEN="$(openssl rand -hex 32)"
cargo run --locked -- serve
```

Use the same token in the shell or process making API calls. Keep it private. The server accepts 32 to 128 ASCII characters chosen from `A-Z`, `a-z`, `0-9`, `-`, `_`, `.`, and `~`. Send the token as `Authorization: Bearer <token>`. The API defaults to HTTP on loopback. The token grants access to sending messages and reading the session's message events.

## Endpoints

| Method and route | Token | Success response |
| --- | --- | --- |
| `GET /healthz` | Optional | `200` and `{"status":"ok"}` when the HTTP process is available |
| `GET /v1/status` | Required | `200` and session status |
| `POST /v1/messages` | Required | `200` and the message ID and recipient JID |
| `GET /v1/events` | Required | `200`, `Content-Type: text/event-stream` |

The status response has three flags. `connected` means the transport is up. `logged_in` means the account is authenticated. `ready` means the protocol engine has finished the initialization needed to send messages.

```json
{"connected":true,"logged_in":true,"ready":true}
```

To send text, set `Content-Type: application/json` and provide the two string fields `to` and `text`. The recipient formats match the CLI. Text is limited to 4,096 UTF-8 bytes and the full JSON body to 32 KiB. A `200` means the protocol engine reported a successful send. Delivery and read receipts are separate events that Rust applications can access through the protocol library. Use the returned message ID to correlate them.

**PowerShell**

```powershell
$headers = @{ Authorization = "Bearer $env:WHATSRUST_API_TOKEN" }
Invoke-RestMethod http://127.0.0.1:8765/v1/status -Headers $headers
$body = @{ to = '+628123456789'; text = 'Hello from the API' } | ConvertTo-Json
Invoke-RestMethod http://127.0.0.1:8765/v1/messages -Method Post -Headers $headers -ContentType 'application/json' -Body $body
curl.exe -N -H "Authorization: Bearer $env:WHATSRUST_API_TOKEN" http://127.0.0.1:8765/v1/events
```

**Bash**

```bash
curl -H "Authorization: Bearer $WHATSRUST_API_TOKEN" http://127.0.0.1:8765/v1/status
curl -H "Authorization: Bearer $WHATSRUST_API_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"to":"+628123456789","text":"Hello from the API"}' \
  http://127.0.0.1:8765/v1/messages
curl -N -H "Authorization: Bearer $WHATSRUST_API_TOKEN" http://127.0.0.1:8765/v1/events
```

Replace the example number with a test number you control. Example `POST` response.

```json
{"id":"MESSAGE_ID","to":"628123456789@s.whatsapp.net"}
```

## SSE events

The stream delivers events published after the subscriber connects. WhatsRust keeps a 256-message in-memory buffer per session. If a subscriber falls behind, a `gap` event reports how many messages it missed. Reconnecting creates a fresh subscription. The server closes streams during shutdown.

```text
event: message
data: {"id":"MESSAGE_ID","chat":"628123456789@s.whatsapp.net","sender":"628123456789@s.whatsapp.net","from_me":false,"is_group":false,"timestamp":1795910400,"text":"Hello"}

event: gap
data: {"missed":12}
```

The `timestamp` field uses Unix seconds and `text` can be `null`. QR codes and link codes go to the local pairing callback. A browser client on the same origin can use a streaming `fetch` request with the Authorization header. The native `EventSource` API has no custom header option.

## API errors

| Status | `error` | Meaning |
| --- | --- | --- |
| `400` | `invalid_json` | Provide a JSON object with exactly two string fields, `to` and `text`. |
| `400` | `invalid_recipient` | The recipient format is invalid. |
| `400` | `invalid_text` | The text is empty, contains only whitespace, or exceeds the byte limit. |
| `401` | `unauthorized` | The Bearer token is missing or invalid. |
| `413` | `body_too_large` | The body exceeds 32 KiB. |
| `415` | `unsupported_media_type` | Use `Content-Type: application/json`. |
| `502` | `send_failed` | The protocol engine reported a send failure. |
| `503` | `session_not_ready` | The session was still initializing when the request arrived. |

```json
{"error":"session_not_ready","message":"WhatsApp session is not ready"}
```

After a `503`, wait for `GET /v1/status` to return `ready: true` before retrying. After a `502` or a client timeout, check whether the message arrived before retrying the POST, since a new request can create a duplicate.
