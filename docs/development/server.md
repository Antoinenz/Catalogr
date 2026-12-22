# The sync server

`catalogr-server` keeps a copy of the library that your computers sync with. Each computer also holds the whole library, so everything keeps working while the server is off. It wants a computer that is usually on, and uses very little of it.

It speaks plain HTTP and listens on `127.0.0.1:8446` unless told otherwise. A paired computer sends its token with every request, so either put HTTPS in front of it, or let it listen only on a private network that encrypts, such as Tailscale or WireGuard.

## Install on Linux

Download `catalogr-server-linux-x86_64.tar.gz` or `catalogr-server-linux-aarch64.tar.gz` from [Releases](https://github.com/Antoinenz/Catalogr/releases), then:

```sh
tar xzf catalogr-server-linux-x86_64.tar.gz
cd catalogr-server-linux-x86_64
sudo install -m 755 catalogr-server /usr/local/bin/
sudo useradd --system --home-dir /var/lib/catalogr-server --shell /usr/sbin/nologin catalogr
sudo install -m 644 catalogr-server.service /etc/systemd/system/
sudo systemctl enable --now catalogr-server
```

## HTTPS

With Tailscale, this puts it on your tailnet with a certificate, at `https://<machine>.<tailnet>.ts.net:8446`:

```sh
sudo tailscale serve --bg --https=8446 http://127.0.0.1:8446
```

With Caddy and a domain:

```
catalogr.example.com {
    reverse_proxy 127.0.0.1:8446
}
```

## Pair a computer

On the server:

```sh
sudo -u catalogr catalogr-server pair --data /var/lib/catalogr-server
```

It prints a code that works once, for ten minutes. In Catalogr choose Library, then Sync, and type the server's address and the code. From a terminal, with the app closed, `catalogr --pair <address> <code>` does the same.

Once one computer is paired, it can make the codes for the others: Sync, then Pair another computer.

## Commands

| Command | Does |
|---|---|
| `serve` | Runs the server |
| `pair` | Prints a code for pairing a computer |
| `devices` | Lists the paired computers |
| `remove <id>` | Stops a computer from syncing |
| `backup <folder>` | Copies the databases into a folder, safely while the server runs |

All of them need `--data <folder>`, or `CATALOGR_DATA`. To listen somewhere else, use `--listen <address>` or `CATALOGR_LISTEN`.

## Backups

`backup` writes `library.sqlite` and `server.sqlite`. Back up that folder together with `library/pictures` in the data folder, where files never change once written.

To restore, stop the server and put `library.sqlite` and the pictures back in `library/`, and `server.sqlite` next to that folder, all owned by `catalogr`. Computers notice that the server has gone back in time and send what it is missing.

With no backup at all, only the pairing is lost: set up a new server and pair each computer again.

## Updating

Replace the program and run `sudo systemctl restart catalogr-server`. Computers and server can be updated one at a time.
