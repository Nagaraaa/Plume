//! Use the same receipt, selection and recovery functions as a live removal.
//! All data and the backup folder are under the private child process root.
use super::*;

#[test]
fn personal_files_in_exact_profiles() {
    with_hives(
        "coverage::profiles::personal_files_in_exact_profiles",
        |root, _, _| {
            assert_eq!(cleanup::envpath("APPDATA"), root.join("Roaming"));
            assert!(cleanup::vault().unwrap().starts_with(root));
            for (index, marker) in [
                r"bin\budget.PdF",
                r"nested\work.DOCX",
                "personal.kdbx",
                "db.KEYX.old",
                r"Backup\items.dat",
                r"keys\payload.bin",
                "family.JPG",
                "Game.sav",
                "notes.txt",
                "profile.ini.bak",
                "photos.zip",
                "personal.sqlite3",
                "contacts.db",
                "offline.DB3",
            ]
            .iter()
            .enumerate()
            {
                let app = App {
                    name: format!("Fictional Writer {index}"),
                    ..App::default()
                };
                let root = root
                    .join(if index % 2 == 0 { "Local" } else { "Roaming" })
                    .join(&app.name);
                fs::create_dir(&root).unwrap();
                fs::write(root.join("cache.dat"), b"cache").unwrap();
                let scan = || {
                    let mut rows = cleanup::leftovers(&app, false, false).unwrap();
                    residue::restrict(&mut rows);
                    rows.into_iter()
                        .find(|row| Path::new(&row.path) == root)
                        .unwrap()
                };
                let mut item = scan();
                assert!(item.movable);
                let doc = root.join(marker);
                fs::create_dir_all(doc.parent().unwrap()).unwrap();
                fs::write(&doc, b"personal").unwrap();
                let protected = scan();
                assert!(!protected.movable, "{marker}");
                assert_eq!(protected.note, "Données personnelles possibles");
                // Even the correct current size and timestamp cannot override the veto.
                item.bytes = protected.bytes;
                item.modified = protected.modified;
                assert!(cleanup::hold(&item).is_err());
                assert!(cleanup::saved().unwrap().is_empty());
                assert_eq!(fs::read(&doc).unwrap(), b"personal");
            }
        },
    );
}

struct Case {
    name: &'static str,
    id: &'static str,
    publisher: &'static str,
    version: &'static str,
    install: &'static str,
    exe: &'static str,
    profile: &'static str,
    files: &'static [(&'static str, &'static str)],
    document: &'static str,
}

#[test]
fn dedicated_profiles() {
    with_hives("coverage::profiles::dedicated_profiles", |root, user, _| {
        let programs = root.join("Apps64");
        let roaming = root.join("Roaming");
        assert_eq!(cleanup::envpath("APPDATA"), roaming);
        assert_eq!(cleanup::envpath("LOCALAPPDATA"), root.join("Local"));
        assert!(cleanup::vault().unwrap().starts_with(root));
        for (folder, id, name, publisher, version, binary, note) in [
            (
                "HeidiSQL",
                "HeidiSQL_is1",
                "HeidiSQL 12.23.0.7453",
                "Ansgar Becker",
                "12.23.0.7453",
                "heidisql.exe",
                "Dossier de profil vide",
            ),
            (
                "MPC-HC",
                "{2ACBF1FA-F5C3-4B19-A774-B22A31F231B9}_is1",
                "MPC-HC 2.8.6 (64-bit)",
                "MPC-HC Team",
                "2.8.6",
                "mpc-hc64.exe",
                "Liste de lecture de l’application",
            ),
            (
                "Greenshot",
                "Greenshot_is1",
                "Greenshot 1.3.328",
                "Greenshot",
                "1.3.328",
                "Greenshot.exe",
                "Préférences de l’application",
            ),
        ] {
            let install = programs.join(folder);
            let exe = install.join(binary);
            let remove = install.join("unins000.exe");
            let profile = roaming.join(folder);
            fs::create_dir(&install).unwrap();
            fs::create_dir(&profile).unwrap();
            for path in [&exe, &remove] {
                fs::write(path, b"fixture only").unwrap();
            }
            let app = App {
                id: format!("HKLM:{id}"),
                key: format!(r"HKLM\{CATALOG}\{id}"),
                kind: "EXE".into(),
                scope: "PC".into(),
                name: name.into(),
                publisher: publisher.into(),
                version: version.into(),
                icon: exe.display().to_string(),
                location: format!("{}\\", install.display()),
                uninstall: format!("\"{}\"", remove.display()),
                ..App::default()
            };
            let capture = |peers: &[App]| residue::capture_profile_fixture(&app, &programs, peers);
            assert!(capture(&[]).is_none());
            let marker = profile.join("default.mpcpl");
            if folder == "Greenshot" {
                // Filenames, a plausible first line or a generic PNG do not suffice.
                fs::write(
                    profile.join("Greenshot.ini"),
                    b"; Greenshot core configuration\r\n[Core]\r\nMailApiTo=private",
                )
                .unwrap();
                let local = root.join("Local").join(folder);
                fs::create_dir(&local).unwrap();
                fs::write(local.join("Greenshot.log"), b"[Greenshot] INFO - private").unwrap();
                fs::write(
                    local.join("greenshot.png"),
                    b"\x89PNG\r\n\x1a\nuser screenshot",
                )
                .unwrap();
                assert!(capture(&[]).is_none());
                continue;
            }
            if folder == "HeidiSQL" {
                let key = user.create_subkey(r"Software\HeidiSQL").unwrap().0;
                key.set_value("MainWinWidth", &810u32).unwrap();
                key.set_value("MainWinHeight", &460u32).unwrap();
                for field in [
                    "ColWidths_MainForm.ListDatabases",
                    "ColWidths_MainForm.ListTables",
                ] {
                    key.set_value(field, &"80,100,150").unwrap();
                }
            } else {
                let key = user.create_subkey(r"Software\MPC-HC\MPC-HC").unwrap().0;
                key.set_value("ExePath", &exe.display().to_string())
                    .unwrap();
                let empty = "\u{feff}MPCPLAYLIST\r\n";
                fs::write(&marker, empty).unwrap();
                assert!(capture(&[]).is_some());
                let history = key.create_subkey("MediaHistory").unwrap().0;
                let slot = history.create_subkey("Item123").unwrap().0;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs() as u32;
                let media = r"Z:\Film.mkv";
                let auto = format!("{empty}1,type,0\r\n1,filename,{media}\r\n1,duration,3389\r\n");
                fs::write(&marker, &auto).unwrap();
                slot.set_value("Filename", &r"Z:\Other.mkv").unwrap();
                slot.set_value("AudioTrackIndex", &0u32).unwrap();
                slot.set_value("FilePosition", &0u32).unwrap();
                slot.set_value("LastOpened", &"16/12/2026 10:00:00")
                    .unwrap();
                history.set_value("LastAdded", &now).unwrap();
                assert!(capture(&[]).is_none());
                slot.set_value("Filename", &media).unwrap();
                history.set_value("LastAdded", &(now - 60)).unwrap();
                assert!(capture(&[]).is_none());
                history.set_value("LastAdded", &now).unwrap();
                for extra in [
                    "1,label,Personal\r\n",
                    "2,type,0\r\n2,filename,Y:\\Second.wav\r\n",
                ] {
                    fs::write(&marker, format!("{auto}{extra}")).unwrap();
                    assert!(capture(&[]).is_none());
                }
                fs::write(&marker, auto).unwrap();
            }
            let peer = App {
                id: "other".into(),
                name: format!("{folder} Beta"),
                ..App::default()
            };
            assert!(capture(std::slice::from_ref(&peer)).is_none());
            let proof = capture(&[]).expect(name);
            fs::rename(&install, root.join(format!("{folder}-parked"))).unwrap();
            let scan = |mode: &str| {
                let mut rows = cleanup::leftovers(&app, false, mode == "deep").unwrap();
                scope::extend(&mut rows, &app, mode, &[]);
                residue::restrict(&mut rows);
                residue::offer(&mut rows, &app, &[], Some(&proof));
                rows.into_iter()
                    .find(|it| Path::new(&it.path) == profile)
                    .expect(name)
            };
            for mode in ["standard", "deep"] {
                let row = scan(mode);
                assert!(row.movable && residue::verified(&row), "{name} {row:?}");
                assert_eq!(row.note, note);
                assert!(
                    residue::recheck(&[&row], &app, std::slice::from_ref(&peer), Some(&proof))
                        .is_err()
                );
            }
            let original = root.join(format!("{folder}-original"));
            fs::rename(&profile, &original).unwrap();
            fs::create_dir(&profile).unwrap();
            if folder == "MPC-HC" {
                fs::copy(original.join("default.mpcpl"), &marker).unwrap();
            }
            assert!(!scan("deep").movable);
            fs::rename(&profile, root.join(format!("{folder}-replacement"))).unwrap();
            fs::rename(original, &profile).unwrap();
            let first = scan("deep");
            let personal = profile.join("personal.sql");
            fs::write(&personal, b"keep").unwrap();
            assert!(!scan("deep").movable);
            assert!(cleanup::hold(&first).is_err());
            fs::rename(&personal, root.join(format!("{folder}-retained.sql"))).unwrap();
            let row = scan("deep");
            let baseline = fingerprint::program(&profile).unwrap();
            residue::recheck(&[&row], &app, &[], Some(&proof)).unwrap();
            cleanup::hold(&row).unwrap();
            assert!(!profile.exists());
            let saved = cleanup::saved().unwrap();
            assert_eq!(saved.len(), 1);
            cleanup::restore(&saved[0]).unwrap();
            assert_eq!(fingerprint::program(&profile).unwrap(), baseline);
            assert!(cleanup::saved().unwrap().is_empty());
        }
    });
}

const CASES: [Case; 3] = [
    Case {
        name: "KeePass Password Safe 2.62", id: "KeePassPasswordSafe2_is1",
        publisher: "Dominik Reichl", version: "2.62",
        install: "KeePass Password Safe 2", exe: "KeePass.exe", profile: "KeePass",
        files: &[("KeePass.config.xml", "<Configuration><Meta><Version>2.62</Version><PreferUserConfiguration>false</PreferUserConfiguration><OmitItemsWithDefaultValues>true</OmitItemsWithDefaultValues></Meta><Application></Application></Configuration>")],
        document: "test.kdbx",
    },
    Case {
        name: "VLC media player", id: "VLC media player", publisher: "VideoLAN", version: "3.0.24",
        install: r"VideoLAN\VLC", exe: "vlc.exe", profile: "vlc",
        files: &[
            ("vlcrc", "\u{feff}###\r\n###  vlc 3.0.24\r\n###\r\n[visual] # Visualizer filter"),
            ("vlc-qt-interface.ini", "[MainWindow]\nadvanced-controls=0\n[General]\n"),
            ("ml.xspf", r#"<playlist xmlns:vlc="http://www.videolan.org/vlc/playlist/ns/0/"><trackList> </trackList></playlist>"#),
        ],
        document: "playlist.xspf",
    },
    Case {
        name: "Notepad++ (64-bit x64)", id: "Notepad++", publisher: "Notepad++ Team", version: "8.9.9.1",
        install: "Notepad++", exe: "notepad++.exe", profile: "Notepad++",
        files: &[
            ("config.xml", "<NotepadPlus><GUIConfigs></GUIConfigs></NotepadPlus>"),
            ("session.xml", r#"<NotepadPlus><Session activeView="0"/></NotepadPlus>"#),
            ("shortcuts.xml", "<NotepadPlus><InternalCommands/></NotepadPlus>"),
            (r"plugins\config\converter.ini", "; ASCII conversion, Notepad++\r\n"),
        ],
        document: r"backup\unsaved.txt",
    },
];

fn separate_xc(programs: &Path, roaming: &Path) -> App {
    let dir = programs.join("KeePassXC");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("KeePassXC.exe"), b"fixture, not executable").unwrap();
    let profile = roaming.join("KeePassXC");
    fs::create_dir(&profile).unwrap();
    fs::write(profile.join("keepassxc.ini"), b"[General]").unwrap();
    let code = "{12345678-9012-3456-7890-123456789012}";
    App {
        id: format!("HKLM:{code}"),
        key: format!(r"HKLM\{CATALOG}\{code}"),
        kind: "MSI".into(),
        name: "KeePassXC".into(),
        version: "2.8.0".into(),
        scope: "PC".into(),
        publisher: "KeePassXC Team".into(),
        uninstall: format!("MsiExec.exe /X{code}"),
        inferred_metadata: true,
        location: format!("{}\\", dir.display()),
        ..App::default()
    }
}

#[test]
fn recognized_profiles() {
    with_hives("coverage::profiles::recognized_profiles", |root, _, _| {
        let roaming = root.join("Roaming");
        assert_eq!(cleanup::envpath("APPDATA"), roaming);
        assert!(cleanup::vault().unwrap().starts_with(root));
        let programs = root.join("Apps64");
        for (case_no, case) in CASES.iter().enumerate() {
            let folder = programs.join(case.install);
            fs::create_dir_all(&folder).unwrap();
            let exe = folder.join(case.exe);
            let wow = case.id == "KeePassPasswordSafe2_is1";
            let uninstall = folder.join(if wow { "unins000.exe" } else { "uninstall.exe" });
            for file in [&exe, &uninstall] {
                fs::write(file, b"fixture only, never executed").unwrap();
            }
            let app = App {
                name: case.name.into(),
                id: format!("{}:{}", if wow { "HKLM32" } else { "HKLM" }, case.id),
                kind: "EXE".into(),
                scope: if wow { "PC · 32 bits" } else { "PC" }.into(),
                key: format!(
                    r"HKLM\Software\{}{}\{}",
                    if wow { r"WOW6432Node\" } else { "" },
                    CATALOG.strip_prefix(r"Software\").unwrap(),
                    case.id
                ),
                version: case.version.into(),
                publisher: case.publisher.into(),
                icon: exe.display().to_string(),
                uninstall: format!("\"{}\"", uninstall.display()),
                inferred_metadata: case.id == "Notepad++",
                location: folder.display().to_string(),
                ..App::default()
            };
            let profile = roaming.join(case.profile);
            for (file, contents) in case.files {
                let path = profile.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, contents).unwrap();
            }
            if case.id == "Notepad++" {
                fs::create_dir(profile.join("themes")).unwrap();
                fs::create_dir(profile.join("backup")).unwrap();
            }
            let peer = App {
                id: "HKCU:peer".into(),
                name: format!("{} Beta", case.profile),
                ..App::default()
            };
            let capture = |app: &App, current: &[App]| {
                residue::capture_profile_fixture(app, &programs, current)
            };
            let mut current = vec![];
            if wow {
                let xc = separate_xc(&programs, &roaming);
                for uncertain in [
                    App {
                        publisher: "Other".into(),
                        ..xc.clone()
                    },
                    App {
                        location: folder.display().to_string(),
                        ..xc.clone()
                    },
                    App {
                        icon: exe.display().to_string(),
                        ..xc.clone()
                    },
                    App {
                        uninstall: "MsiExec.exe /X{00000000-0000-0000-0000-000000000000}".into(),
                        ..xc.clone()
                    },
                    App {
                        kind: "EXE".into(),
                        ..xc.clone()
                    },
                ] {
                    let peers = std::slice::from_ref(&uncertain);
                    assert!(capture(&app, peers).is_none());
                    let mut hints = vec![];
                    residue::profile_hint(&mut hints, &app, peers);
                    assert_eq!(hints.len(), 1);
                    assert_eq!(hints[0].note, "Autre application inscrite");
                    assert!(!hints[0].movable);
                }
                let owns_path = App {
                    location: profile.display().to_string(),
                    ..xc.clone()
                };
                let mut hints = vec![];
                residue::profile_hint(&mut hints, &app, &[owns_path]);
                assert!(hints.is_empty());
                current.push(xc);
            }
            if case.profile == "vlc" {
                // Both observed layouts must work. A non-empty crash folder
                // or an unknown nested folder vetoes the entire profile.
                assert!(capture(&app, &current).is_some());
                let dump = profile.join("crashdump");
                fs::create_dir(&dump).unwrap();
                let sub = dump.join("nested");
                fs::create_dir(&sub).unwrap();
                assert!(capture(&app, &current).is_none());
                fs::rename(sub, root.join("unexpected-subfolder")).unwrap();
                let memory = dump.join("vlc.dmp");
                fs::write(&memory, b"private").unwrap();
                assert!(capture(&app, &current).is_none());
                fs::rename(memory, root.join("kept.dmp")).unwrap();
            }
            assert!(capture(&app, std::slice::from_ref(&peer)).is_none());
            assert!(capture(
                &App {
                    publisher: "Other".into(),
                    ..app.clone()
                },
                &[]
            )
            .is_none());
            assert!(capture(
                &App {
                    icon: uninstall.display().to_string(),
                    ..app.clone()
                },
                &[]
            )
            .is_none());
            let mut installed = current.clone();
            installed.push(app.clone());
            let proof = capture(&app, &installed).expect(case.name);
            let neighbor = roaming.join(format!("{} Backup", scope::basic_name(case.name)));
            fs::create_dir_all(&neighbor).unwrap();
            fs::write(neighbor.join("keep.txt"), b"keep").unwrap();
            // The test substitutes only the vendor step. No executable runs.
            fs::rename(&folder, root.join(format!("parked-{case_no}"))).unwrap();
            if case.id == "Notepad++" {
                fs::rename(profile.join("themes"), root.join("empty-themes")).unwrap();
            }
            let scan = |mode: &str, credential: Option<&residue::Proof>| {
                let mut rows = cleanup::leftovers(&app, false, mode == "deep").unwrap();
                scope::extend(&mut rows, &app, mode, &current);
                residue::restrict(&mut rows);
                residue::offer(&mut rows, &app, &current, credential);
                assert!(rows.iter().all(|i| Path::new(&i.path) != neighbor));
                let matches: Vec<_> = rows
                    .into_iter()
                    .filter(|r| Path::new(&r.path) == profile)
                    .collect();
                assert_eq!(matches.len(), 1, "{}", case.name);
                matches[0].clone()
            };
            let baseline = fingerprint::program(&profile).unwrap();
            assert!(!scan("deep", None).movable);
            let parked = root.join(format!("identical-{case_no}"));
            fs::rename(&profile, &parked).unwrap();
            for (file, contents) in case.files {
                let path = profile.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, contents).unwrap();
            }
            if case.id == "Notepad++" {
                fs::create_dir(profile.join("backup")).unwrap();
            }
            assert!(
                !scan("deep", Some(&proof)).movable,
                "an identical copy cannot inherit ownership"
            );
            fs::rename(&profile, root.join(format!("copy-{case_no}"))).unwrap();
            fs::rename(parked, &profile).unwrap();
            for mode in ["standard", "deep"] {
                let item = scan(mode, Some(&proof));
                assert!(
                    item.movable && residue::verified(&item),
                    "{} {:?}",
                    case.name,
                    item
                );
                assert_eq!(item.note, "Préférences de l’application");
                assert!(residue::recheck(
                    &[&item],
                    &app,
                    std::slice::from_ref(&peer),
                    Some(&proof)
                )
                .is_err());
                assert!(residue::recheck(&[&item], &app, &[], None).is_err());
            }
            let item = scan("deep", Some(&proof));
            if wow {
                let xc_dir = roaming.join("KeePassXC");
                let parked = root.join("missing-xc");
                fs::rename(&xc_dir, &parked).unwrap();
                assert!(!scan("deep", Some(&proof)).movable);
                assert!(residue::recheck(&[&item], &app, &current, Some(&proof)).is_err());
                fs::rename(parked, xc_dir).unwrap();
            }
            if case.profile == "vlc" {
                let late = profile.join(r"crashdump\vlc.dmp");
                fs::write(&late, b"added later").unwrap();
                assert!(!scan("deep", Some(&proof)).movable);
                assert!(residue::recheck(&[&item], &app, &current, Some(&proof)).is_err());
                assert!(cleanup::hold(&item).is_err());
                fs::rename(late, root.join("late.dmp")).unwrap();
            }
            let doc = profile.join(case.document);
            fs::write(&doc, b"personal").unwrap();
            assert!(residue::recheck(&[&item], &app, &[], Some(&proof)).is_err());
            assert!(!scan("deep", Some(&proof)).movable);
            assert!(cleanup::hold(&item).is_err());
            assert_eq!(fs::read(&doc).unwrap(), b"personal");
            fs::rename(doc, root.join(format!("kept-{case_no}"))).unwrap();
            let fresh = scan("deep", Some(&proof));
            residue::recheck(&[&fresh], &app, &current, Some(&proof)).unwrap();
            cleanup::hold(&fresh).unwrap();
            assert!(!profile.exists());
            if wow {
                assert_eq!(
                    fs::read(roaming.join(r"KeePassXC\keepassxc.ini")).unwrap(),
                    b"[General]"
                );
            }
            let held = cleanup::saved().unwrap();
            assert_eq!(held.len(), 1);
            let backup = cleanup::vault().unwrap().join(&held[0].id).join("contenu");
            assert_eq!(fingerprint::program(&backup).unwrap(), baseline);
            fs::create_dir(&profile).unwrap();
            fs::write(profile.join("new.txt"), b"new settings").unwrap();
            assert!(cleanup::restore(&held[0]).is_err());
            fs::rename(&profile, root.join(format!("reinstalled-{case_no}"))).unwrap();
            cleanup::restore(&held[0]).unwrap();
            assert!(cleanup::saved().unwrap().is_empty());
            assert_eq!(fingerprint::program(&profile).unwrap(), baseline);
            assert_eq!(fs::read(neighbor.join("keep.txt")).unwrap(), b"keep");
            let marker = profile.join(case.files[0].0);
            let before = fs::read(&marker).unwrap();
            fs::write(&marker, vec![b'a'; before.len()]).unwrap();
            assert!(!scan("deep", Some(&proof)).movable);
        }
    })
}
