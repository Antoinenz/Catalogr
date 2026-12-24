//! Two libraries and a server, over real HTTP.
use std::{net::SocketAddr, path::Path};

use catalogr_core::{Change, Drive, Entry, Kind, Library, Pack, Walked, add_drive, new_id};
use catalogr_server::{Accounts, Server, library_folder, pictures_router, router};
use catalogr_sync::{Server as Remote, download_pack, download_pictures, sync_all};
use tempfile::{TempDir, tempdir};

struct Running {
    url: String,
    data: TempDir,
    _runtime: tokio::runtime::Runtime,
}

fn serve(data: TempDir) -> Running {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let server = Server::open(data.path()).unwrap();
    let listener = runtime.block_on(tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    runtime.spawn(async move { axum::serve(listener, router(server)).await.unwrap() });
    Running { url, data, _runtime: runtime }
}

impl Running {
    fn code(&self) -> String {
        Accounts::open(self.data.path()).unwrap().new_code().unwrap()
    }

    fn library(&self, name: &str) -> (TempDir, Library) {
        let folder = tempdir().unwrap();
        let library = Library::open(folder.path()).unwrap();
        Remote::pair(&self.url, &self.code(), name).unwrap().keep(&library).unwrap();
        (folder, library)
    }
}

fn card(name: &str) -> Drive {
    Drive { id: new_id(), name: name.into(), kind: Kind::Sd, ..Default::default() }
}

fn names(library: &Library) -> Vec<String> {
    library.contents().unwrap().drives.into_iter().map(|d| d.name).collect()
}

fn picture(folder: &Path, library: &Library) -> Vec<u8> {
    let hash = library.contents().unwrap().drives.iter().find_map(|d| d.picture.clone()).unwrap();
    std::fs::read(folder.join("pictures").join(hash)).unwrap()
}

#[test]
fn what_one_computer_does_reaches_the_other() {
    let server = serve(tempdir().unwrap());
    let (_a, mut a) = server.library("Mac");
    let (b_folder, mut b) = server.library("Linux");

    let mut drive = card("Ultra");
    drive.picture = Some(a.add_picture(b"a picture").unwrap());
    a.commit(add_drive(&drive)).unwrap();
    assert!(!sync_all(&mut a).unwrap(), "nothing to come in yet");
    assert!(sync_all(&mut b).unwrap());
    assert_eq!(names(&b), ["Ultra"]);
    assert_eq!(picture(b_folder.path(), &b), b"a picture");

    // Both change something before hearing from each other. Different fields both stay, and the
    // later change to the same one wins.
    a.commit(vec![Change::drive(&drive.id, "name", "From A"), Change::drive(&drive.id, "description", "Camera")]).unwrap();
    // Edits in the same millisecond on two computers have no later one.
    std::thread::sleep(std::time::Duration::from_millis(2));
    b.commit(vec![Change::drive(&drive.id, "name", "From B")]).unwrap();
    sync_all(&mut b).unwrap();
    sync_all(&mut a).unwrap();
    sync_all(&mut b).unwrap();
    for library in [&a, &b] {
        let drive = &library.contents().unwrap().drives[0];
        assert_eq!((drive.name.as_str(), drive.description.as_str()), ("From B", "Camera"));
    }
    // Undo doesn't take back what the other computer did. Both of A's edits wrote the name.
    assert!(!a.undo().unwrap());
    assert_eq!(names(&a), ["From B"]);

    // A second round has nothing to say.
    let before = (a.changes_since(0).unwrap().1, b.changes_since(0).unwrap().1);
    sync_all(&mut a).unwrap();
    sync_all(&mut b).unwrap();
    assert!(!sync_all(&mut b).unwrap());
    assert_eq!(before.1, b.changes_since(0).unwrap().1);
}

#[test]
fn lists_of_files_reach_the_other_computer() {
    let server = serve(tempdir().unwrap());
    let (_a, mut a) = server.library("Mac");
    let (_b, mut b) = server.library("Windows");
    let drive = card("Ultra");
    a.commit(add_drive(&drive)).unwrap();
    let entry = Entry { path: "holiday.mov".into(), folder: false, size: 9, modified: 0 };
    a.add_list(&drive.id, &["1111-1111".into()], "EOS", Walked { entries: vec![entry.clone()], unread: 0 }, "2026-12-22T10:00:00").unwrap();
    sync_all(&mut a).unwrap();
    assert!(sync_all(&mut b).unwrap());
    let list = b.contents().unwrap().lists[0].clone();
    assert_eq!(b.entries(&list).unwrap().unwrap(), [entry]);
}

#[test]
fn a_lot_of_changes_go_in_pieces() {
    let server = serve(tempdir().unwrap());
    let (_a, mut a) = server.library("Mac");
    let drives: Vec<Drive> = (0..600).map(|n| card(&format!("Card {n:04}"))).collect();
    a.commit(drives.iter().flat_map(add_drive).collect()).unwrap();
    sync_all(&mut a).unwrap();
    let (_b, mut b) = server.library("Linux");
    sync_all(&mut b).unwrap();
    assert_eq!(names(&b).len(), 600);
    assert_eq!(names(&a), names(&b));
}

#[test]
fn a_server_that_lost_its_library_is_filled_again() {
    let first = serve(tempdir().unwrap());
    let (_a, mut a) = first.library("Mac");
    a.commit(add_drive(&card("Ultra"))).unwrap();
    sync_all(&mut a).unwrap();

    // The same accounts, and nothing else.
    let data = tempdir().unwrap();
    std::fs::copy(first.data.path().join("server.sqlite"), data.path().join("server.sqlite")).unwrap();
    let url = first.url.clone();
    let second = serve(data);
    a.set_setting("sync.server", Some(&second.url)).unwrap();
    assert_ne!(url, second.url);
    sync_all(&mut a).unwrap();
    let kept = Library::open(&library_folder(second.data.path()));
    assert!(kept.is_err(), "the server holds it while it runs");
    let (_b, mut b) = second.library("Linux");
    sync_all(&mut b).unwrap();
    assert_eq!(names(&b), ["Ultra"]);
}

#[test]
fn only_paired_computers_get_in() {
    let server = serve(tempdir().unwrap());
    let refused = |result: anyhow::Result<Remote>| result.unwrap_err().to_string();
    assert!(refused(Remote::pair(&server.url, "AAAA-AAAA", "x")).contains("code isn't right"));
    let code = server.code();
    // However it is typed, and only once.
    let typed = code.to_lowercase().replace('-', " ");
    let remote = Remote::pair(&server.url, &typed, "Mac").unwrap();
    assert!(refused(Remote::pair(&server.url, &code, "Thief")).contains("code isn't right"));

    // Another computer can be let in from this one, and thrown out again.
    let other = Remote::pair(&server.url, &remote.code().unwrap().code, "Linux").unwrap();
    let devices = remote.devices().unwrap();
    let mut listed: Vec<_> = devices.iter().map(|d| (d.name.as_str(), d.this)).collect();
    listed.sort_unstable();
    assert_eq!(listed, [("Linux", false), ("Mac", true)]);
    let id = devices.iter().find(|d| !d.this).unwrap().id.clone();
    remote.remove(&id).unwrap();
    assert!(other.devices().unwrap_err().to_string().contains("Pair it again"));
    remote.remove("this").unwrap();
    assert!(remote.devices().is_err());

    // Guessing closes the door.
    let code = server.code();
    for _ in 0..10 {
        let _ = Remote::pair(&server.url, "WRONGONE", "x");
    }
    assert!(Remote::pair(&server.url, &code, "late").is_err());
}

/// Adds a pack of one made-up picture to a library.
fn add_pack(library: &Path, number: &str, picture: &[u8]) {
    let folder = tempdir().unwrap();
    let db = rusqlite::Connection::open(folder.path().join("catalog.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE images (model_number TEXT, product_name TEXT, section TEXT, capacity TEXT, view TEXT, local_path TEXT)").unwrap();
    db.execute("INSERT INTO images VALUES (?1, 'A card', 'memory-cards/sd-cards', '64GB', 'front', 'card.png')", [number]).unwrap();
    drop(db);
    std::fs::write(folder.path().join("card.png"), picture).unwrap();
    Library::add_pack(folder.path(), library, |bytes| Ok(bytes.to_vec())).unwrap();
}

fn models(library: &Path) -> Vec<(String, Vec<u8>)> {
    let picture = |hash: &str| std::fs::read(Pack::picture_path(library, hash).unwrap()).unwrap();
    Pack::open(library).models.iter().map(|m| (m.number.clone(), picture(&m.picture))).collect()
}

#[test]
fn pictures_come_from_a_web_server() {
    // What is published is a copy of a library's `models` folder.
    let published = tempdir().unwrap();
    add_pack(published.path(), "FIRST-01", b"one");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let listener = runtime.block_on(tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let serve = pictures_router(published.path().to_path_buf());
    runtime.spawn(async move { axum::serve(listener, serve).await.unwrap() });

    let here = tempdir().unwrap();
    assert!(download_pack(&url, here.path()).unwrap());
    assert!(!download_pack(&url, here.path()).unwrap(), "nothing newer");
    // Only the list comes, until a picture is wanted.
    let wanted = Pack::open(here.path()).pictures();
    assert!(!Pack::picture_path(here.path(), &wanted[0]).unwrap().exists());
    download_pictures(&url, here.path(), &wanted).unwrap();
    download_pictures(&url, here.path(), &wanted).unwrap();
    assert_eq!(models(here.path()), [("FIRST-01".into(), b"one".to_vec())]);

    std::thread::sleep(std::time::Duration::from_millis(2));
    add_pack(published.path(), "SECOND-01", b"two");
    assert!(download_pack(&url, here.path()).unwrap());
    download_pictures(&url, here.path(), &Pack::open(here.path()).pictures()).unwrap();
    assert_eq!(models(here.path()), [("SECOND-01".into(), b"two".to_vec())]);

    // A pack somebody added themselves stays.
    add_pack(here.path(), "OWN-01", b"mine");
    std::thread::sleep(std::time::Duration::from_millis(2));
    add_pack(published.path(), "THIRD-01", b"three");
    assert!(!download_pack(&url, here.path()).unwrap());
    assert_eq!(models(here.path()), [("OWN-01".into(), b"mine".to_vec())]);
}
