//! A short real task for each outside library macros commonly use, early and late bound, on both
//! engines (dc-wl30b). On Windows the registered classes answer; elsewhere the portable ones do.
//! A class this machine lacks is reported as not installed, never as passed.

use super::*;

const MISSING: &str = "not installed";

struct Task {
    name: &'static str,
    prog_id: &'static str,
    /// The library's name and id, and the class to declare.
    library: (&'static str, &'static str, &'static str),
    /// Statements that use `x` and set `Go`. `File` is a path to create, `Folder` one that exists.
    body: &'static str,
    answer: &'static str,
    /// Whether Windows itself brings the library.
    with_windows: bool,
    /// Whether the late and the early form run on Linux.
    linux: (bool, bool),
}

const TASKS: &[Task] = &[
    Task {
        name: "Dictionary",
        prog_id: "Scripting.Dictionary",
        library: ("Scripting", "{420B2830-E718-11CF-893D-00A0C9054228}", "Dictionary"),
        body: "x.Add \"a\", 1\nx.Item(\"b\") = 2\nx(\"b\") = x(\"b\") + 1\nGo = x.Count & x.Exists(\"a\") & Join(x.Keys, \",\") & x(\"b\")",
        answer: "2Truea,b3",
        with_windows: true,
        linux: (true, true),
    },
    Task {
        name: "FileSystemObject names",
        prog_id: "Scripting.FileSystemObject",
        library: ("Scripting", "{420B2830-E718-11CF-893D-00A0C9054228}", "FileSystemObject"),
        body: "Go = x.GetBaseName(\"b.tar.txt\") & \"|\" & x.GetExtensionName(\"b.tar.txt\")",
        answer: "b.tar|txt",
        with_windows: true,
        linux: (true, true),
    },
    Task {
        name: "RegExp",
        prog_id: "VBScript.RegExp",
        library: ("VBScript_RegExp_55", "{3F4DACA7-160D-11D2-A8E9-00104B365C9F}", "RegExp"),
        body: "x.Pattern = \"(\\d+)-(\\w)\"\nGo = x.Replace(\"12-a\", \"$2$1\") & x.Execute(\"12-a\")(0).SubMatches(0) & x.Test(\"a\")",
        answer: "a1212False",
        with_windows: true,
        linux: (true, true),
    },
    Task {
        name: "WScript.Shell",
        prog_id: "WScript.Shell",
        library: ("IWshRuntimeLibrary", "{F935DC20-1CF0-11D0-ADB9-00C04FD58A0B}", "WshShell"),
        body: "Go = x.ExpandEnvironmentStrings(\"a%NO_SUCH_NAME_7%b\")",
        answer: "a%NO_SUCH_NAME_7%b",
        with_windows: true,
        linux: (true, true),
    },
    Task {
        name: "ADODB.Stream",
        prog_id: "ADODB.Stream",
        library: ("ADODB", "{B691E011-1797-432E-907A-4D8C69339129}", "Stream"),
        body: "x.Type = 2\nx.Charset = \"utf-8\"\nx.Open\nx.WriteText \"abc\"\nx.Position = 0\nGo = x.ReadText\nx.Close",
        answer: "abc",
        with_windows: true,
        linux: (true, true),
    },
    Task {
        name: "ADODB.Recordset",
        prog_id: "ADODB.Recordset",
        library: ("ADODB", "{B691E011-1797-432E-907A-4D8C69339129}", "Recordset"),
        body: "x.Fields.Append \"N\", 3\nx.Open\nx.AddNew\nx!N = 7\nx.Update\nx.MoveFirst\nGo = x!N.Value & x.RecordCount\nx.Close",
        answer: "71",
        with_windows: true,
        linux: (false, false),
    },
    Task {
        name: "DAO",
        prog_id: "DAO.DBEngine.120",
        library: ("DAO", "{4AC9E1DA-5BAD-4AC7-86E3-24F4CDCECA28}", "DBEngine"),
        body: "Dim db As Object, rs As Object\nSet db = x.CreateDatabase(File, \";LANGID=0x0409;CP=1252;COUNTRY=0\")\ndb.Execute \"CREATE TABLE T (N LONG)\"\ndb.Execute \"INSERT INTO T (N) VALUES (7)\"\nSet rs = db.OpenRecordset(\"SELECT N FROM T\")\nGo = rs!N.Value\nrs.Close\ndb.Close",
        answer: "7",
        with_windows: false,
        linux: (false, false),
    },
    Task {
        name: "MSXML",
        prog_id: "MSXML2.DOMDocument.6.0",
        library: ("MSXML2", "{F5078F18-C551-11D3-89B9-0000F81FE221}", "DOMDocument60"),
        body: "x.async = False\nGo = x.loadXML(\"<a><b>t</b><c/></a>\") & x.documentElement.childNodes.Length & x.selectSingleNode(\"/a/b\").Text",
        answer: "True2t",
        with_windows: true,
        linux: (true, true),
    },
    Task {
        // Nothing listens on the discard port, so the request fails without leaving the machine.
        name: "WinHttp",
        prog_id: "WinHttp.WinHttpRequest.5.1",
        library: ("WinHttp", "{662901FC-6951-4854-9EB2-D9A2570F2B2E}", "WinHttpRequest"),
        body: "x.Open \"GET\", \"http://127.0.0.1:9/\", False\nx.SetRequestHeader \"X-Test\", \"1\"\nOn Error Resume Next\nx.Send\nGo = Err.Number <> 0",
        answer: "True",
        with_windows: true,
        linux: (false, false),
    },
    Task {
        name: "Shell.Application",
        prog_id: "Shell.Application",
        library: ("Shell32", "{50A7E9B0-70EF-11D1-B75A-00A0C90564FE}", "Shell"),
        body: "Dim where As Variant\nwhere = Folder\nGo = Not (x.NameSpace(where) Is Nothing)",
        answer: "True",
        with_windows: true,
        linux: (false, false),
    },
];

fn run(task: &Task, early: bool, backend: Backend) -> String {
    let (library, id, class) = task.library;
    let (ty, make) = if early {
        (format!("{library}.{class}"), format!("New {library}.{class}"))
    } else {
        ("Object".into(), format!("CreateObject(\"{}\")", task.prog_id))
    };
    let source = format!(
        "Option Explicit\nPublic Function Go(ByVal File As String, ByVal Folder As String) As String\nDim x As {ty}\nOn Error Resume Next\nSet x = {make}\nIf Err.Number = 429 Then Go = \"{MISSING}\": Exit Function\nOn Error GoTo 0\n{}\nEnd Function\n",
        task.body
    );
    let references = if early {
        ProjectReferences::of_source_libraries(&[(library.into(), Some(id.into()))])
    } else {
        ProjectReferences::none()
    };
    let mut context = LoadContext::default().with_policy(crate::policy::PolicyMode::Full);
    if cfg!(not(windows)) {
        // The portable classes work on a session's files.
        let policy = crate::files::HostPolicy {
            windows_faithful: true,
            ..crate::files::HostPolicy::native()
        };
        context = context.with_files(crate::files::FileSession::new(policy));
    }
    let loaded = match load_project_with_references(
        &context,
        &[ProjectModule { name: "Api".into(), kind: ModuleKind::Standard, source: source.as_str().into() }],
        &references,
        1_000_000,
        Some(backend),
    ) {
        Ok(loaded) => loaded,
        Err(error) => return format!("load: {error}"),
    };
    let folder = std::env::temp_dir();
    let file = folder.join(format!("dnacalc_library_{}_{early}_{backend:?}.accdb", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let arguments = [&file, &folder].map(|path| ProcedureArg::Text(path.display().to_string()));
    let result = loaded.run_procedure_recorded("Api", "Go", &arguments, 1_000_000).0;
    let _ = std::fs::remove_file(&file);
    match result {
        Ok(ProcedureResult::Text(text)) => text,
        // An early class of a library this machine lacks does not compile.
        Err(error) if format!("{error:?}").contains(&format!("Type library {library} is unavailable")) => MISSING.into(),
        other => format!("{other:?}"),
    }
}

#[test]
fn common_libraries_work_early_and_late_on_both_engines() {
    let mut wrong = Vec::new();
    // Windows on ARM doesn't find ADO by its name; bound early it works.
    let no_ado_by_name = cfg!(target_arch = "aarch64")
        || cfg!(target_arch = "x86_64") && std::env::var("PROCESSOR_IDENTIFIER").is_ok_and(|name| name.starts_with("ARM"));
    for task in TASKS {
        for backend in [Backend::Interpreter, Backend::Jit] {
            let late = run(task, false, backend);
            for (early, got) in [(false, late.clone()), (true, run(task, true, backend))] {
                let form = if early { "early" } else { "late" };
                let row = format!("{:<24} {form:<5} {backend:?}: {got}", task.name);
                println!("{row}");
                let installed = if cfg!(windows) {
                    // A library that answers late must also bind early.
                    task.with_windows && (early || !no_ado_by_name || !task.name.starts_with("ADODB")) || late != MISSING
                } else if early {
                    task.linux.1
                } else {
                    task.linux.0
                };
                if got != if installed { task.answer } else { MISSING } {
                    wrong.push(row);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
