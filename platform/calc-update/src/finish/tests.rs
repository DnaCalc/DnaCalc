use super::*;
use crate::{Entry, Found, place::SIGNATURE, sha256};
use std::{cell::{Cell, RefCell}, collections::BTreeMap, io::Cursor};

const PRODUCT: &str = "dna-calc-test";
const SITE: &str = "https://dnacalc.test/updates/";

/// A site and an installation, in a folder of their own.
struct Try {
    folder: PathBuf,
    keys: minisign::KeyPair,
    site: BTreeMap<String, Vec<u8>>,
    asked: RefCell<Vec<String>>,
}

impl Drop for Try {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

const FILES: [(&str, &str); 3] = [("dna-calc", "old program"), ("XLCALL32.DLL", "old library"), ("README.txt", "the same")];

/// Large enough that a patch is smaller than the file.
fn bulk(text: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..40_000u32).flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes()).collect();
    bytes.splice(20_000..20_000, text.bytes());
    bytes
}

impl Try {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("dna-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("install")).unwrap();
        let it = Self { folder, keys: minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap(), site: BTreeMap::new(), asked: RefCell::default() };
        for (name, text) in FILES {
            fs::write(it.installed(name), bulk(text)).unwrap();
        }
        it
    }

    fn installed(&self, name: &str) -> PathBuf {
        self.folder.join("install").join(name)
    }

    fn place(&self, build: u64) -> Place {
        let program = Program { product: PRODUCT.into(), formerly: None, helpers: vec!["CalcVBA".into()], build, keys: vec![self.keys.pk.to_base64()], site: SITE.into() };
        Place::new(program, &self.installed("dna-calc"), &self.folder.join("updates")).unwrap()
    }

    /// What finishes the update runs from the prepared files, and is of the new build.
    fn finisher(&self, place: &Place) -> Place {
        Place::told(Program { build: 2, ..place.program.clone() }, &place.install, &place.exe, place.state())
    }

    fn publish(&mut self, files: &[(&str, Vec<u8>)]) {
        let mut list = Vec::new();
        for (name, new) in files {
            let mut sent = |kind: &str, bytes: Vec<u8>| {
                let file_name = format!("{}.{kind}", name.replace('/', "-"));
                let file = json!({ "file": file_name, "size": bytes.len(), "sha256": sha256(&bytes) });
                self.site.insert(file_name, bytes);
                file
            };
            let whole = sent("whole", crate::patch::pack(new).unwrap());
            let old = fs::read(self.folder.join("install").join(name)).unwrap_or_default();
            let mut patch = sent("patch", crate::patch::make(&old, new).unwrap());
            patch["from"] = json!(sha256(&old));
            let patches = if old.is_empty() { vec![] } else { vec![patch] };
            list.push(json!({ "name": name, "size": new.len(), "sha256": sha256(new), "whole": whole, "patches": patches }));
        }
        self.sign(json!({ "format": release::FORMAT, "product": PRODUCT, "version": "0.3.0", "build": 2, "notes": ["Faster"], "files": list }));
    }

    fn sign(&mut self, list: Value) {
        let list = list.to_string().into_bytes();
        let signature = minisign::sign(None, &self.keys.sk, Cursor::new(&list), None, None).unwrap().to_string();
        self.site.insert(LIST.into(), list);
        self.site.insert(SIGNATURE.into(), signature.into_bytes());
    }

    fn publish_usual(&mut self) {
        self.publish(&[("dna-calc", bulk("new program")), ("XLCALL32.DLL", bulk("new library")), ("README.txt", bulk("the same")), ("share/new/Tool.dll", bulk("a new file"))]);
    }

    fn check(&self, place: &Place) -> Result<Found, String> {
        self.asked.borrow_mut().clear();
        place.check(&|url, most| {
            let name = url.strip_prefix(SITE).unwrap();
            self.asked.borrow_mut().push(name.to_owned());
            match self.site.get(name) {
                Some(bytes) if bytes.len() as u64 > most => Err("too long".to_owned()),
                found => Ok(found.cloned()),
            }
        })
    }

    fn prepared(&mut self) -> (Place, Release) {
        self.publish_usual();
        let place = self.place(1);
        let Ok(Found::Ready(release)) = self.check(&place) else { panic!("not prepared") };
        (place, release)
    }

    fn is(&self, program: &str, library: &str) -> bool {
        fs::read(self.installed("dna-calc")).unwrap() == bulk(program) && fs::read(self.installed("XLCALL32.DLL")).unwrap() == bulk(library)
    }
}

const QUICK: Patience = Patience {
    answer: Duration::from_secs(5),
    clients: Duration::from_millis(60),
    locked: Duration::from_millis(500),
    start: Duration::from_secs(5),
    look: Duration::from_millis(10),
};

fn moves(new: &Path, old: &Path) -> io::Result<()> {
    fs::rename(new, old)
}

/// Native-only: reads and writes files. A patch gives the new file back, whatever became of the old one's parts.
#[test]
fn a_patch_makes_the_new_file() {
    let old = bulk("one");
    let mut moved = old[90_000..].to_vec();
    moved.extend_from_slice(&old[..70_000]);
    let zeros = vec![0u8; 300_000];
    let mut dotted = zeros.clone();
    dotted.iter_mut().step_by(977).for_each(|byte| *byte = 7);
    let cases: [(&[u8], &[u8]); 9] = [
        (&old, &old), (&old, &moved), (&moved, &old), (&old, b""), (b"", &old), (b"abc", b"abd"), (&zeros, &dotted), (&dotted, &zeros), (b"", b""),
    ];
    for (n, (old, new)) in cases.into_iter().enumerate() {
        let patch = crate::patch::make(old, new).unwrap();
        let mut made = Vec::new();
        crate::patch::apply(&mut Cursor::new(old), &patch, new.len() as u64, &mut made).unwrap();
        assert!(made == new, "case {n}");
        let mut whole = Vec::new();
        crate::patch::unpack(&crate::patch::pack(new).unwrap(), new.len() as u64, &mut whole).unwrap();
        assert!(whole == new, "case {n}");
    }
    assert!(crate::patch::make(&old, &moved).unwrap().len() < 2_000, "a moved part costs next to nothing");
}

/// Native-only: a patch that was tampered with or cut off ends in an error or in other bytes, never in a longer file.
#[test]
fn a_damaged_patch_does_no_harm() {
    let (old, new) = (bulk("one"), bulk("another"));
    let patch = crate::patch::make(&old, &new).unwrap();
    for at in 0..patch.len().min(400) {
        for change in [1u8, 0x80, 0xff] {
            let mut bad = patch.clone();
            bad[at] ^= change;
            let mut made = Vec::new();
            let _ = crate::patch::apply(&mut Cursor::new(&old), &bad, new.len() as u64, &mut made);
            assert!(made.len() <= new.len());
        }
        let mut made = Vec::new();
        let whole = crate::patch::apply(&mut Cursor::new(&old), &patch[..at], new.len() as u64, &mut made).is_ok();
        assert!(!whole || made == new, "cut at {at}");
    }
}

/// Native-only: the installed file is patched, and what did not change is not fetched.
#[test]
fn an_update_fetches_the_patches_of_what_changed() {
    let mut it = Try::new("patches");
    let (place, release) = it.prepared();
    assert_eq!(*it.asked.borrow(), [LIST, SIGNATURE, "dna-calc.patch", "XLCALL32.DLL.patch", "share-new-Tool.dll.whole"]);
    assert_eq!((release.version.as_str(), release.notes.as_slice()), ("0.3.0", ["Faster".to_owned()].as_slice()));
    assert_eq!(fs::read(place.ready_folder().join("dna-calc")).unwrap(), bulk("new program"));
    assert!(it.is("old program", "old library"), "the installation is only read");
    // Asked again, it is prepared already.
    assert_eq!(it.check(&place), Ok(Found::Ready(release)));
    assert_eq!(it.asked.borrow().len(), 2);
    fs::create_dir_all(it.installed("share/new")).unwrap();
    fs::write(it.installed("share/new/Tool.dll"), bulk("a new file")).unwrap();
    assert_eq!(it.check(&it.place(2)), Ok(Found::Nothing), "the program is this release already");
}

/// Native-only: a program that is just being started has a copy of the locks for a moment, and holds nobody up.
#[cfg(unix)]
#[test]
fn a_lock_that_is_let_go_is_free_at_once() {
    let it = Try::new("locks");
    let (path, done) = (it.folder.join("lock"), std::sync::atomic::AtomicBool::new(false));
    std::thread::scope(|threads| {
        threads.spawn(|| {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                Command::new("true").status().unwrap();
            }
        });
        let taken = (0..20_000).filter(|_| lock_file(&path).unwrap().try_lock().is_err()).count();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(taken, 0);
    });
}

/// Native-only: without a patch that fits, or with a damaged one, the whole file comes.
#[test]
fn a_changed_program_or_a_bad_patch_takes_the_whole_file() {
    let mut it = Try::new("whole");
    it.publish_usual();
    it.site.get_mut("XLCALL32.DLL.patch").unwrap()[60] ^= 1;
    fs::write(it.installed("dna-calc"), "somebody changed it").unwrap();
    let place = it.place(1);
    assert!(matches!(it.check(&place), Ok(Found::Ready(_))));
    let asked = it.asked.borrow().clone();
    assert_eq!(asked[2..], ["dna-calc.whole", "XLCALL32.DLL.patch", "XLCALL32.DLL.whole", "share-new-Tool.dll.whole"]);
}

/// Native-only: whatever the site or somebody on the way changes, nothing is prepared.
#[test]
fn nothing_is_taken_that_the_signature_does_not_cover() {
    let refused = |name: &str, change: &dyn Fn(&mut Try)| {
        let mut it = Try::new(name);
        it.publish_usual();
        change(&mut it);
        let place = it.place(1);
        let answer = it.check(&place);
        assert!(answer.is_err() && place.ready().is_none(), "{name}: {answer:?}");
        answer.unwrap_err()
    };
    let text = |it: &Try| String::from_utf8(it.site[LIST].clone()).unwrap();
    refused("list", &|it| {
        let list = text(it).replace("0.3.0", "0.3.1");
        it.site.insert(LIST.into(), list.into_bytes());
    });
    refused("other-key", &|it| {
        let own = std::mem::replace(&mut it.keys, minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap());
        let list = serde_json::from_str(&text(it)).unwrap();
        it.sign(list);
        it.keys = own;
    });
    refused("no-signature", &|it| drop(it.site.remove(SIGNATURE)));
    refused("empty-signature", &|it| drop(it.site.insert(SIGNATURE.into(), Vec::new())));
    refused("file", &|it| {
        for kind in ["patch", "whole"] {
            it.site.get_mut(&format!("dna-calc.{kind}")).unwrap()[70] ^= 4;
        }
    });
    // Signed, and still not for this program or not in its folder.
    for (name, from, to) in [
        ("product", PRODUCT, "dna-calc-other"), ("format", "dna.update/1", "dna.update/9"), ("path", "\"README.txt\"", "\"../README.txt\""), ("root", "\"README.txt\"", "\"/README.txt\""),
        ("inner-path", "\"README.txt\"", "\"share/../../README.txt\""), ("stream", "\"README.txt\"", "\"README.txt:x\""),
        ("backslash", "\"README.txt\"", "\"..\\\\README.txt\""), ("device", "\"README.txt\"", "\"nul.txt\""), ("twice", "\"README.txt\"", "\"DNA-CALC\""),
        ("without-program", "\"name\":\"dna-calc\"", "\"name\":\"other\""),
    ] {
        refused(name, &|it| {
            let list = text(it);
            assert!(list.contains(from), "{name}");
            it.sign(serde_json::from_str(&list.replace(from, to)).unwrap());
        });
    }
}

/// Native-only: before a first release is out the site has no list, and that is no trouble.
#[test]
fn a_site_without_a_list_has_no_update() {
    let it = Try::new("no-list");
    assert_eq!(it.check(&it.place(1)), Ok(Found::Nothing));
}

/// Native-only: an older release, signed as it is, is not an update.
#[test]
fn an_older_release_is_no_update() {
    let mut it = Try::new("older");
    it.publish_usual();
    assert_eq!(it.check(&it.place(3)), Ok(Found::Nothing));
}

/// Native-only: an updater that knew no `more` installs this build without those files, and the new program fetches them,
/// and only them.
#[test]
fn files_that_an_older_updater_left_out_come_afterwards() {
    let mut it = Try::new("left-out");
    it.publish_usual();
    fs::write(it.installed("dna-calc"), bulk("new program")).unwrap();
    fs::write(it.installed("XLCALL32.DLL"), bulk("new library")).unwrap();
    let place = it.place(2);
    assert!(matches!(it.check(&place), Ok(Found::Ready(_))));
    assert_eq!(*it.asked.borrow(), [LIST, SIGNATURE, "share-new-Tool.dll.whole"]);
    drop(place.enter(Kind::Window, &[]).unwrap());
    assert_eq!(finish(&it.finisher(&place), How::Closed, &QUICK), Outcome::Updated);
    assert_eq!(fs::read(it.installed("share/new/Tool.dll")).unwrap(), bulk("a new file"));
    assert_eq!(it.check(&place), Ok(Found::Nothing));
}

/// Native-only: where the person may not write, the update is only told of.
#[test]
fn a_package_of_the_system_is_only_told_of_the_update() {
    let mut it = Try::new("elsewhere");
    it.publish_usual();
    let place = it.place(1);
    fs::remove_dir_all(it.folder.join("install")).unwrap();
    assert!(matches!(it.check(&place), Ok(Found::Elsewhere(_))));
}

/// Native-only: the program is exchanged last, and a file in use is tried again.
#[test]
fn a_file_in_use_is_waited_for() {
    let mut it = Try::new("in-use");
    let (place, release) = it.prepared();
    let (refusals, order) = (Cell::new(2), RefCell::new(Vec::new()));
    let replace = |new: &Path, old: &Path| {
        if refusals.get() > 0 {
            refusals.set(refusals.get() - 1);
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        order.borrow_mut().push(old.file_name().unwrap().to_owned());
        moves(new, old)
    };
    exchange(&place, &release, &QUICK, &replace).unwrap();
    assert!(it.is("new program", "new library"));
    assert_eq!(*order.borrow(), ["XLCALL32.DLL", "Tool.dll", "dna-calc"]);
    assert_eq!(fs::read(it.installed("share/new/Tool.dll")).unwrap(), bulk("a new file"));
    it.place(2).starts_well();
    let left: Vec<_> = fs::read_dir(it.folder.join("install")).unwrap().flatten().map(|file| file.file_name()).collect();
    assert_eq!(left.len(), 4, "{left:?}");
}

/// Native-only: a file that stays in use leaves everything as it was, and says what to do.
#[test]
fn a_file_that_stays_in_use_changes_nothing() {
    let mut it = Try::new("stays-in-use");
    let (place, release) = it.prepared();
    let replace = |new: &Path, old: &Path| {
        if old.ends_with("dna-calc") { Err(io::ErrorKind::PermissionDenied.into()) } else { moves(new, old) }
    };
    let why = exchange(&place, &release, &QUICK, &replace).unwrap_err();
    assert_eq!(why, "another program is using dna-calc");
    assert!(it.is("old program", "old library"));
    assert!(!place.state().join(JOURNAL).exists() && !it.installed("dna-calc.new").exists());
}

/// Native-only: wherever the exchange is cut off, the program is there, and the next start has all files of one version.
#[test]
fn an_exchange_that_is_cut_off_is_settled_at_the_next_start() {
    for at in 0..=3 {
        let mut it = Try::new(&format!("cut-{at}"));
        let (place, release) = it.prepared();
        let done = Cell::new(0);
        let cut = |new: &Path, old: &Path| {
            assert!(it.installed("dna-calc").exists());
            if done.replace(done.get() + 1) >= at { panic!("the computer goes off") } else { moves(new, old) }
        };
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| exchange(&place, &release, &QUICK, &cut)));
        std::panic::set_hook(quiet);
        if ended.is_ok() {
            // Cut off between the last file and the end of the journal.
            fs::rename(place.state().join(KEPT), place.state().join(JOURNAL)).unwrap();
        }
        assert!(matches!(place.enter(Kind::Window, &[]).unwrap(), Entry::Runs(_)));
        assert!(if at < 3 { it.is("old program", "old library") } else { it.is("new program", "new library") }, "cut at {at}");
        assert!(!place.state().join(JOURNAL).exists());
    }
}

/// A program that runs under any name. `sleep` is none where one program is all of coreutils and goes by its name.
#[cfg(unix)]
const ANY_NAME: &str = "/bin/sh";

/// A program that runs, as `name` in the installation, until it is killed or let go: it waits for a line.
/// `cp` writes the file, not this process: a program that another test is just starting would have a copy of the open
/// file for a moment, and the system starts no program that is open for writing ("Text file busy").
#[cfg(unix)]
fn runs_from(it: &Try, name: &str) -> std::process::Child {
    let program = it.installed(name);
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    assert!(Command::new("cp").arg(ANY_NAME).arg(&program).status().unwrap().success());
    Command::new(program).args(["-c", "read line"]).stdin(Stdio::piped()).spawn().unwrap()
}

/// Native-only: CalcVBA's service runs on after its last use. It is put aside, and goes once it has ended.
#[cfg(unix)]
#[test]
#[cfg_attr(target_os = "macos", ignore = "macOS does not say that a program runs, and DNA Calc has no updates for Macs yet")]
fn a_helper_that_runs_is_put_aside() {
    for name in ["calcvba-service.exe", "CalcVBA/calcvba-service.exe"] {
        puts_aside(name);
    }
}

#[cfg(unix)]
fn puts_aside(name: &str) {
    let mut it = Try::new("helper");
    let mut helper = runs_from(&it, name);
    it.publish(&[("dna-calc", bulk("new program")), ("XLCALL32.DLL", bulk("new library")), (name, bulk("new helper"))]);
    let place = it.place(1);
    let Ok(Found::Ready(release)) = it.check(&place) else { panic!("not prepared") };
    assert_eq!(in_the_way(&place, &release), None);
    exchange(&place, &release, &QUICK, &moves).unwrap();
    assert_eq!(fs::read(it.installed(name)).unwrap(), bulk("new helper"));
    assert!(runs(&it.installed(&format!("{name}.old"))));
    helper.kill().unwrap();
    helper.wait().unwrap();
    tidy(&place);
    assert!(!it.installed(&format!("{name}.old")).exists() && !place.state().join(KEPT).exists());
}

/// Native-only: the product has another name since. The new program finishes the update that the old one prepared, and then
/// takes none of the old name. The state of an installation that is gone goes.
#[test]
fn a_product_can_have_another_name() {
    let mut it = Try::new("renamed");
    let (place, _) = it.prepared();
    let renamed = |formerly: Option<&str>| {
        let finisher = it.finisher(&place);
        let program = Program { product: "dnacalc-test".into(), formerly: formerly.map(str::to_owned), ..finisher.program };
        Place { program, ..finisher }
    };
    assert!(matches!(finish(&renamed(Some("dna-calc-other")), How::Closed, &QUICK), Outcome::Failed(_)));
    assert!(matches!(finish(&renamed(None), How::Closed, &QUICK), Outcome::Failed(_)));
    assert!(it.is("old program", "old library"));
    let new = renamed(Some(PRODUCT));
    assert_eq!(finish(&new, How::Closed, &QUICK), Outcome::Updated);
    assert!(it.is("new program", "new library"));
    assert!(new.ready().is_none() && it.check(&new).is_err());

    let (here, updates) = (it.folder.join("DnaCalc/dna-calc"), it.folder.join("updates"));
    fs::create_dir_all(here.parent().unwrap()).unwrap();
    fs::write(&here, "").unwrap();
    crate::forget(&here, &it.installed("dna-calc"), &updates).unwrap();
    assert!(place.state().exists(), "its program is there");
    fs::remove_dir_all(it.folder.join("install")).unwrap();
    crate::forget(&here, &it.installed("dna-calc"), &updates).unwrap();
    assert!(!place.state().exists());
}

/// Native-only: DNA Calc IDE is open. Its folder changes only once it is closed; a release that leaves it alone does not wait.
#[cfg(unix)]
#[test]
#[cfg_attr(target_os = "macos", ignore = "macOS does not say that a program runs, and DNA Calc has no updates for Macs yet")]
fn an_open_program_in_a_folder_keeps_the_whole_folder() {
    let mut it = Try::new("inner");
    let mut editor = runs_from(&it, "IDE/CalcIDE.exe");
    let same = fs::read(ANY_NAME).unwrap();
    let publish = |it: &mut Try, library: &str| {
        it.publish(&[("dna-calc", bulk("new program")), ("XLCALL32.DLL", bulk("new library")), ("IDE/CalcIDE.exe", same.clone()), ("IDE/Tool.dll", bulk(library))]);
        let place = it.place(1);
        let Ok(Found::Ready(release)) = it.check(&place) else { panic!("not prepared") };
        (place, release)
    };
    fs::write(it.installed("IDE/Tool.dll"), bulk("old tool")).unwrap();
    let (place, release) = publish(&mut it, "old tool");
    assert_eq!(in_the_way(&place, &release), None);
    fs::remove_dir_all(place.state()).unwrap();
    let (place, release) = publish(&mut it, "new tool");
    assert_eq!(in_the_way(&place, &release).as_deref(), Some("IDE"));
    place.ask_to_close().unwrap();
    let finisher = it.finisher(&place);
    let Outcome::Failed(why) = finish(&finisher, How::Now, &QUICK) else { panic!("it did not wait") };
    assert!(why.contains("IDE is open"), "{why}");
    assert_eq!(finish(&finisher, How::Closed, &Patience { answer: Duration::from_millis(100), ..QUICK }), Outcome::Waits);
    assert!(it.is("old program", "old library") && place.ready().is_some());
    editor.kill().unwrap();
    editor.wait().unwrap();
    assert_eq!(finish(&finisher, How::Closed, &QUICK), Outcome::Updated);
    assert_eq!(fs::read(it.installed("IDE/Tool.dll")).unwrap(), bulk("new tool"));
}

/// Another DNA Calc, as this process sees it.
fn runs_beside(place: &Place, kind: &str) -> crate::Held {
    let file = lock_file(&place.state().join("running").join(format!("4000000.{kind}"))).unwrap();
    file.lock().unwrap();
    file
}

/// Native-only: with a program that nobody can ask, the update says why it did not come, and stays prepared.
#[test]
fn a_program_that_another_one_uses_keeps_its_files() {
    let mut it = Try::new("client");
    let (place, _) = it.prepared();
    let _client = runs_beside(&place, "client");
    place.ask_to_close().unwrap();
    let finisher = it.finisher(&place);
    let Outcome::Failed(why) = finish(&finisher, How::Now, &QUICK) else { panic!("it did not wait") };
    assert!(why.contains("another program is using DNA Calc"));
    assert!(it.is("old program", "old library") && place.ready().is_some());
    assert!(place.take_outcome().unwrap().contains("was not updated"));
}

/// Native-only: the update waits for the other DNA Calc's workbooks, and stays prepared when the person keeps one open.
#[test]
fn the_person_can_keep_a_workbook_open() {
    let mut it = Try::new("kept-open");
    let (place, _) = it.prepared();
    let _other = runs_beside(&place, "window");
    place.ask_to_close().unwrap();
    let finisher = it.finisher(&place);
    std::thread::scope(|threads| {
        let finishes = threads.spawn(|| finish(&finisher, How::Now, &QUICK));
        while !place.closing() {
            sleep(QUICK.look);
        }
        assert!(matches!(place.enter(Kind::Window, &[]).unwrap(), Entry::Leaves), "a DNA Calc that starts meanwhile leaves its file");
        place.take_files();
        place.stay_open();
        assert_eq!(finishes.join().unwrap(), Outcome::Waits);
    });
    assert!(it.is("old program", "old library") && place.ready().is_some());
}

/// Native-only, with small shell scripts as the program: all DNA Calcs close, the new one opens their files; and one that
/// ends at once is taken back out.
#[cfg(unix)]
#[test]
fn the_new_program_opens_the_files_and_a_bad_one_goes_back() {
    for good in [true, false] {
        let mut it = Try::new(if good { "good" } else { "bad" });
        let state = it.place(1).state().to_owned();
        let opened = it.folder.join("opened");
        let script = |name: &str, end: &str| {
            format!("#!/bin/sh\nfor f in \"$@\"; do echo \"{name} $f\" >> '{}'; done\n{end}\n", opened.display()).into_bytes()
        };
        fs::write(it.installed("dna-calc"), script("old", "exit 0")).unwrap();
        fs::set_permissions(it.installed("dna-calc"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let well = format!("echo 2 > '{}/started-well'; sleep 0.2", state.display());
        it.publish(&[("dna-calc", script("new", if good { &well } else { "exit 3" })), ("XLCALL32.DLL", bulk("new library"))]);
        let place = it.place(1);
        assert!(matches!(it.check(&place), Ok(Found::Ready(_))));
        let other = runs_beside(&place, "window");
        place.ask_to_close().unwrap();
        let finisher = it.finisher(&place);
        let outcome = std::thread::scope(|threads| {
            let finishes = threads.spawn(|| finish(&finisher, How::Now, &QUICK));
            while !place.closing() {
                sleep(QUICK.look);
            }
            place.leave_files(&[PathBuf::from("/books/One.xlsx"), PathBuf::from("/books/Two.xlsx")]).unwrap();
            drop(other);
            finishes.join().unwrap()
        });
        let library = fs::read(it.installed("XLCALL32.DLL")).unwrap();
        let since = Instant::now();
        let said = loop {
            let said = fs::read_to_string(&opened).unwrap_or_default();
            // One program for each file, and neither waits for the other.
            let name = if good { "new" } else { "old" };
            if ["One", "Two"].iter().all(|book| said.contains(&format!("{name} /books/{book}.xlsx\n"))) || since.elapsed() > QUICK.answer {
                break said;
            }
            sleep(QUICK.look);
        };
        if good {
            assert_eq!(outcome, Outcome::Updated);
            assert!(said.contains("new /books/One.xlsx\n") && said.contains("new /books/Two.xlsx\n"), "{said}");
            assert_eq!(library, bulk("new library"));
        } else {
            assert_eq!(outcome, Outcome::WentBack);
            assert!(said.contains("old /books/One.xlsx\n") && said.contains("old /books/Two.xlsx\n"), "{said}");
            assert_eq!(library, bulk("old library"));
            assert_eq!(it.check(&place), Ok(Found::Nothing), "a build that did not start is not offered again");
            assert!(place.take_outcome().unwrap().contains("went back"));
        }
    }
}

/// The program of the next test: this one again, which stays for a while.
#[test]
#[ignore = "started by a_program_that_runs_keeps_its_file"]
fn stays() {
    sleep(Duration::from_secs(4));
}

/// Native-only: a DNA Calc that no lock file shows, such as one of another person of this computer, keeps all files, and the
/// update takes them once it has ended. Windows Server 2025 itself would exchange the program.
#[test]
#[cfg_attr(target_os = "macos", ignore = "macOS does not say that a program runs, and DNA Calc has no updates for Macs yet")]
fn a_program_that_runs_keeps_its_file() {
    let mut it = Try::new("runs");
    let own = std::env::current_exe().unwrap();
    fs::copy(&own, it.installed("dna-calc")).unwrap();
    let own = sha256_of(&own).unwrap();
    it.publish(&[("dna-calc", bulk("new program")), ("XLCALL32.DLL", bulk("new library"))]);
    let place = it.place(1);
    let Ok(Found::Ready(release)) = it.check(&place) else { panic!("not prepared") };
    let mut running = Command::new(it.installed("dna-calc")).args(["--ignored", "--exact", "finish::tests::stays"]).spawn().unwrap();
    let touched = Cell::new(false);
    let replace = |new: &Path, old: &Path| {
        touched.set(true);
        moves(new, old)
    };
    let why = exchange(&place, &release, &QUICK, &replace).unwrap_err();
    assert_eq!(why, "another program is using dna-calc");
    assert!(!touched.get(), "nothing is exchanged and taken back under a program that runs");
    assert_eq!(sha256_of(&it.installed("dna-calc")).unwrap(), own);
    assert_eq!(fs::read(it.installed("XLCALL32.DLL")).unwrap(), bulk("old library"));
    let patient = Patience { locked: Duration::from_secs(20), ..QUICK };
    exchange(&place, &release, &patient, &replace).unwrap();
    running.wait().unwrap();
    assert!(it.is("new program", "new library"));
}

/// A file of two versions ago, left under its second name, does not come back when the next update fails.
#[test]
fn what_an_earlier_exchange_left_does_not_come_back() {
    let mut it = Try::new("left");
    let (place, release) = it.prepared();
    fs::write(it.installed("XLCALL32.DLL.old"), bulk("older library")).unwrap();
    fs::write(place.ready_folder().join("dna-calc"), "changed on disk").unwrap();
    let why = exchange(&place, &release, &QUICK, &moves).unwrap_err();
    assert!(why.contains("has changed on disk"), "{why}");
    assert!(it.is("old program", "old library"));
}
