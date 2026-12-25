//! Essai E5 devenu permanent : ce que le worker isolé ne peut pas faire.
//! Le programme de test se relance lui-même dans l'isolement.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tp_platform::files::{FileId, free_space, publish};
use tp_platform::sandbox::{Access, Sandbox};
use tp_platform::system;

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("platform-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Exécuté dans l'isolement par le test suivant ; sans effet sinon.
#[test]
fn probe() {
    if std::env::args().all(|a| a != "--quiet") {
        return;
    }
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        let (verb, target) = line.split_once(' ').unwrap();
        let done = match verb {
            "read" => fs::read(target).is_ok(),
            "write" => fs::write(target, b"x").is_ok(),
            "list" => fs::read_dir(target).is_ok(),
            "connect" => {
                let limit = Duration::from_secs(3);
                TcpStream::connect_timeout(&target.parse().unwrap(), limit).is_ok()
            }
            "run" => std::process::Command::new(target).arg("/?").spawn().is_ok(),
            "allocate" => {
                let mut v: Vec<u8> = Vec::new();
                v.try_reserve_exact(target.parse().unwrap()).is_ok()
            }
            _ => panic!(),
        };
        println!("\nPROBE {}", if done { "yes" } else { "no" });
    }
}

struct Probe {
    worker: tp_platform::sandbox::Worker,
    send: File,
    receive: BufReader<File>,
}

impl Probe {
    fn new(dir: &Path) -> Self {
        let program = dir.join("bin").join("probe.exe");
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::create_dir_all(dir.join("work")).unwrap();
        if !program.exists() {
            fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        }
        let sandbox = Sandbox::open("TeraPhoto.Studio.Test").unwrap();
        for _ in 0..2 {
            sandbox.grant(&program, Access::RunFile).unwrap();
            sandbox
                .grant(&dir.join("work"), Access::WriteFolder)
                .unwrap();
        }
        let arguments = ["--quiet", "--exact", "probe", "--nocapture"];
        let work = dir.join("work");
        let (worker, pipes) = sandbox
            .spawn(&program, &arguments, &work, 512 << 20, false)
            .unwrap();
        Self {
            worker,
            send: pipes.to_worker,
            receive: BufReader::new(pipes.from_worker),
        }
    }

    fn can(&mut self, what: String) -> bool {
        writeln!(self.send, "{what}").unwrap();
        loop {
            let mut line = String::new();
            assert!(
                self.receive.read_line(&mut line).unwrap() > 0,
                "arrêté sur : {what}"
            );
            if let Some(answer) = line.trim().strip_prefix("PROBE ") {
                return answer == "yes";
            }
        }
    }
}

/// Sans identité dans Windows, rien ne démarre ; la refaire suffit, sans redonner les droits.
#[test]
fn a_lost_identity_is_repaired() {
    const NAME: &str = "TeraPhoto.Studio.Test.Repair";
    let dir = folder("repair");
    let program = dir.join("probe.exe");
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let sandbox = Sandbox::open(NAME).unwrap();
    sandbox.grant(&program, Access::RunFile).unwrap();
    sandbox.grant(&dir, Access::WriteFolder).unwrap();
    let start = || sandbox.spawn(&program, &["--list"], &dir, 512 << 20, false);
    assert!(start().is_ok());
    Sandbox::remove(NAME).unwrap();
    assert!(start().is_err(), "Windows a changé : réparation inutile ?");
    sandbox.repair().unwrap();
    assert!(start().is_ok());
    Sandbox::remove(NAME).unwrap();
}

#[test]
fn an_isolated_worker_reaches_only_its_folder() {
    let dir = folder("sandbox");
    fs::write(dir.join("original.jpg"), b"photo").unwrap();
    let mut p = Probe::new(&dir);
    fs::write(dir.join("work/copy.bin"), b"copie").unwrap();
    let at = |name: &str| dir.join(name).display().to_string();

    assert!(p.can(format!("read {}", at("work/copy.bin"))));
    assert!(p.can(format!("write {}", at("work/result.bin"))));
    assert!(p.can(format!("allocate {}", 100 << 20)));

    assert!(
        !p.can(format!("read {}", at("original.jpg"))),
        "original lu"
    );
    assert!(
        !p.can(format!("write {}", at("original.jpg"))),
        "original modifié"
    );
    assert!(
        !p.can(format!("write {}", at("intruder.txt"))),
        "écrit à côté"
    );
    assert!(
        !p.can(format!("write {}", at("bin/probe.exe"))),
        "programme modifié"
    );
    let profile = std::env::var("USERPROFILE").unwrap();
    assert!(!p.can(format!("list {profile}")), "profil lu");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    assert!(!p.can(format!("connect {address}")), "service local joint");
    assert!(!p.can("connect 1.1.1.1:443".into()), "Internet joint");
    let system = std::env::var("SystemRoot").unwrap();
    assert!(
        !p.can(format!(r"run {system}\System32\where.exe")),
        "programme lancé"
    );
    assert!(
        !p.can(format!("allocate {}", 700u64 << 20)),
        "mémoire sans limite"
    );

    assert_eq!(fs::read(dir.join("original.jpg")).unwrap(), b"photo");
    assert!(!p.worker.wait(Duration::ZERO));
    p.worker.kill();
    assert!(p.worker.wait(Duration::from_secs(5)));
    drop(p);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_the_application_side_stops_the_worker() {
    let dir = folder("orphan");
    let p = Probe::new(&dir);
    let Probe {
        worker,
        send,
        receive,
    } = p;
    drop(worker);
    // Le bout du worker est fermé : la lecture se termine.
    let mut lines = receive.lines();
    while let Some(Ok(_)) = lines.next() {}
    drop(send);
    // Windows rend le programme quelques instants après l'arrêt : preuve qu'il est fini.
    let limit = Instant::now() + Duration::from_secs(5);
    while fs::remove_dir_all(&dir).is_err() {
        assert!(Instant::now() < limit, "le worker tourne encore");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Deux moteurs démarrent ensemble dans l'application : travaux et aperçus.
#[test]
fn workers_can_start_at_the_same_moment() {
    let dirs = ["a", "b", "c"].map(|n| folder(&format!("together-{n}")));
    std::thread::scope(|s| {
        for dir in &dirs {
            s.spawn(|| {
                for _ in 0..4 {
                    let mut p = Probe::new(dir);
                    assert!(p.can("allocate 1000".into()));
                    p.worker.kill();
                    assert!(p.worker.wait(Duration::from_secs(5)));
                }
            });
        }
    });
}

#[test]
fn publishing_never_replaces_a_file() {
    let dir = folder("publish");
    let (a, b) = (dir.join("a.partial"), dir.join("é à 写真.jpg"));
    fs::write(&a, b"new").unwrap();
    publish(&a, &b).unwrap();
    assert!(!a.exists());
    fs::write(&a, b"other").unwrap();
    let e = publish(&a, &b).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&b).unwrap(), b"new");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_hard_link_is_recognised_as_the_same_file() {
    let dir = folder("identity");
    let (a, b, c) = (dir.join("a"), dir.join("b"), dir.join("c"));
    fs::write(&a, b"x").unwrap();
    fs::hard_link(&a, &b).unwrap();
    fs::write(&c, b"x").unwrap();
    let id = |p: &Path| FileId::of(&File::open(p).unwrap()).unwrap();
    assert_eq!(id(&a), id(&b));
    assert_ne!(id(&a), id(&c));
    assert_eq!(id(&a).text().len(), 49);
    assert!(free_space(&dir).unwrap() > 0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_computer_describes_itself() {
    let (name, build) = system::windows_version();
    assert!(name.starts_with("Windows") && build.parse::<u32>().unwrap() > 10_000);
    assert!(system::memory() > 1 << 30);
    assert!(system::cpu_name().is_some());
    for gpu in system::gpus() {
        assert!(!gpu.name.is_empty());
    }
}
