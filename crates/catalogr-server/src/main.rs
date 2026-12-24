use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, Result, bail};
use catalogr_server::{Accounts, CODE_MINUTES, Server, library_folder, pictures_router, router};

const HELP: &str = "Keeps one copy of a Catalogr library that your computers sync with.

Usage: catalogr-server [command] --data <folder>

  serve                Run the server (the default)
  pictures             Offer the picture pack in <folder>/models to anyone, without sync
  pair                 Print a code for pairing a computer
  devices              List the paired computers
  remove <id>          Stop a computer from syncing
  backup <folder>      Copy the databases into a folder, safely while the server runs

  --data <folder>      Where everything is kept. Also CATALOGR_DATA
  --listen <address>   Where to listen, 127.0.0.1:8446 unless said. Also CATALOGR_LISTEN
  --version            Print the version

It speaks plain HTTP. Put it behind something that does HTTPS, or keep it on a private network.";

struct Options {
    command: Vec<String>,
    data: PathBuf,
    listen: SocketAddr,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options> {
    let mut command = vec![];
    let mut data = std::env::var_os("CATALOGR_DATA").map(PathBuf::from);
    let mut listen = std::env::var("CATALOGR_LISTEN").unwrap_or_else(|_| "127.0.0.1:8446".into());
    while let Some(arg) = args.next() {
        match &*arg {
            "--data" => data = Some(args.next().context("--data needs a folder after it")?.into()),
            "--listen" => listen = args.next().context("--listen needs an address after it")?,
            _ if arg.starts_with('-') => bail!("there is no option '{arg}'\n\n{HELP}"),
            _ => command.push(arg),
        }
    }
    let data = data.context("say where to keep everything with --data <folder>")?;
    let listen = listen.parse().with_context(|| format!("'{listen}' isn't an address such as 127.0.0.1:8446"))?;
    Ok(Options { command, data, listen })
}

#[tokio::main]
async fn main() -> Result<()> {
    let first = std::env::args().nth(1);
    if let Some("--version" | "--help") = first.as_deref() {
        match first.as_deref() {
            Some("--version") => println!("catalogr-server {}", env!("CARGO_PKG_VERSION")),
            _ => println!("{HELP}"),
        }
        return Ok(());
    }
    let options = options(std::env::args().skip(1))?;
    let command: Vec<&str> = options.command.iter().map(String::as_str).collect();
    match command[..] {
        [] | ["serve"] => {
            let server = Server::open(&options.data)?;
            serve(options.listen, router(server)).await?
        }
        ["pictures"] => serve(options.listen, pictures_router(options.data)).await?,
        ["pair"] => {
            let code = Accounts::open(&options.data)?.new_code()?;
            println!("{code}\nType this into Catalogr within {CODE_MINUTES} minutes.");
        }
        ["devices"] => {
            for device in Accounts::open(&options.data)?.devices("")? {
                println!("{}  {}  added {}, last seen {}", device.id, device.name, device.added, device.seen);
            }
        }
        ["remove", id] => {
            if !Accounts::open(&options.data)?.remove(id)? {
                bail!("there is no computer with the ID {id}");
            }
        }
        ["backup", to] => backup(&options.data, &PathBuf::from(to))?,
        _ => bail!("there is no command '{}'\n\n{HELP}", command.join(" ")),
    }
    Ok(())
}

async fn serve(listen: SocketAddr, app: axum::Router) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(listen).await.with_context(|| format!("can't listen on {listen}"))?;
    println!("catalogr-server {} on {}", env!("CARGO_PKG_VERSION"), listener.local_addr()?);
    let stop = async {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            if let Ok(mut end) = signal(SignalKind::terminate()) {
                tokio::select! { _ = end.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
                return;
            }
        }
        _ = tokio::signal::ctrl_c().await;
    };
    axum::serve(listener, app).with_graceful_shutdown(stop).await.context("the server stopped")
}

/// Pictures never change once written, so they can be copied as they are.
fn backup(data: &std::path::Path, to: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("can't create {}", to.display()))?;
    let accounts = Accounts::open(data)?;
    for (file, copy) in [(None, "server.sqlite"), (Some(library_folder(data).join("library.sqlite")), "library.sqlite")] {
        let copy = to.join(copy);
        // SQLite won't write over a file that is there.
        if copy.exists() {
            std::fs::remove_file(&copy)?;
        }
        match file {
            None => accounts.backup(&copy)?,
            Some(file) => {
                let db = rusqlite::Connection::open(&file).with_context(|| format!("can't open {}", file.display()))?;
                db.busy_timeout(std::time::Duration::from_secs(30))?;
                db.execute("VACUUM INTO ?1", [copy.to_string_lossy()])?;
            }
        }
    }
    Ok(())
}
