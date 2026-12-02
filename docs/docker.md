# Run WhatsRust with Docker

Run these commands from the directory that contains the `Dockerfile`. Use a Docker engine that runs Linux containers. The HTTP API instructions also use Docker Compose.

## Build and pair

Build the image and create a named volume for the SQLite session.

```sh
docker build -t whatsrust:local .
docker volume create whatsrust-session
docker run --rm -it --mount source=whatsrust-session,target=/data whatsrust:local listen
```

Open **Linked devices → Link a device** in WhatsApp on your phone and scan the QR code in the terminal. The `-it` flags keep the terminal interactive so the pairing prompt can be displayed. Press `Ctrl+C` to stop. The next container that mounts `whatsrust-session` at `/data` reuses the linked device.

Run the same command again to receive messages. Replace `listen` with `ping` to try the optional self-chat test or use `listen --pair-phone +628123456789` to request a link code for your account. [CLI guide](cli.md)

## Serve the HTTP API

Stop any listener using the session volume first. Generate a token in the shell where you will run Compose.

**PowerShell**

```powershell
$tokenBytes = [byte[]]::new(32)
$rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
$rng.GetBytes($tokenBytes)
$rng.Dispose()
$env:WHATSRUST_API_TOKEN = [BitConverter]::ToString($tokenBytes).Replace('-', '')
```

**Bash**

```bash
export WHATSRUST_API_TOKEN="$(openssl rand -hex 32)"
```

Start the API using the same named volume.

```sh
docker compose up -d --build
docker compose ps
curl http://127.0.0.1:8765/healthz
```

The expected health response is `{"status":"ok"}`. Use `curl.exe` in Windows PowerShell if `curl` is an alias. Health reports that the HTTP process is available. Use the authenticated `GET /v1/status` endpoint to check whether the linked session is ready to send messages. [API authentication and request examples](http.md)

Compose binds the API to `0.0.0.0` inside the container and publishes it at `127.0.0.1:8765` on the host. Keep the API token private.

## Stop or update

```sh
docker compose logs -f whatsrust
docker compose down
```

The external `whatsrust-session` volume holds the SQLite database and linked-device credentials. Compose reuses it on the next start. Run one container per session volume. The image runs as UID and GID `10001`, so a host directory mounted at `/data` needs to be writable by that user. For a source update, rebuild with `docker compose up -d --build`.
