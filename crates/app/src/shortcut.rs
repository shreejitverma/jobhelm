//! A normal way to open JobHelm, for people who do not use a terminal.
//!
//! It is made on the user's own computer, for this user only. It holds the
//! path of this program and nothing else, so running it again after the
//! program moved brings it up to date. JobHelm never starts by itself.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{Kind, Problem};

/// The name that macOS and Linux know JobHelm by.
const ID: &str = "io.github.shreejitverma.jobhelm";

/// What to start: the program, and what to tell it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// This program.
    pub program: PathBuf,
    /// Its options, when the user chose a data folder or a port.
    pub options: Vec<String>,
}

fn failed(error: &io::Error) -> Problem {
    Problem::new(
        Kind::Internal,
        format!("JobHelm could not make the shortcut ({error})."),
    )
}

/// Makes the shortcut, or brings it up to date, and says where it is.
pub fn create(target: &Target, home: &Path) -> Result<&'static str, Problem> {
    if cfg!(target_os = "macos") {
        mac::create(target, home)?;
        Ok("JobHelm is in your Applications folder. Open it from there, or search for JobHelm.")
    } else if cfg!(windows) {
        windows::create(target, home)?;
        Ok("JobHelm is in your Start menu.")
    } else {
        linux::create(target, home)?;
        Ok("JobHelm is in your applications menu.")
    }
}

/// Takes the shortcut away. Fine when there is none.
pub fn remove(home: &Path) -> Result<&'static str, Problem> {
    let removed = if cfg!(target_os = "macos") {
        mac::remove(home)?
    } else if cfg!(windows) {
        windows::remove(home)?
    } else {
        linux::remove(home)?
    };
    Ok(if removed {
        "The shortcut is gone. Your data and the program are still there."
    } else {
        "There is no shortcut to remove."
    })
}

/// Starts JobHelm on its own, so that the shortcut is done at once and can be
/// used again. Problems are then shown in a window, since there is no terminal.
pub fn start_in_background(target: &Target) -> io::Result<()> {
    let mut command = Command::new(&target.program);
    command
        .args(&target.options)
        .arg("--in-background")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        // A group of its own, so that closing what started it does not stop it.
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
    }
    #[cfg(windows)]
    {
        const DETACHED_PROCESS: u32 = 0x8;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
        std::os::windows::process::CommandExt::creation_flags(
            &mut command,
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
        );
    }
    command.spawn().map(drop)
}

/// Shows a problem to someone who has no terminal open.
pub fn show_problem(text: &str) {
    let mut command;
    if cfg!(target_os = "macos") {
        command = Command::new("/usr/bin/osascript");
        // The text is an argument, so nothing in it can be taken for a command.
        command.args([
            "-e",
            "on run argv",
            "-e",
            "display alert \"JobHelm\" message (item 1 of argv)",
            "-e",
            "end run",
            text,
        ]);
    } else if cfg!(windows) {
        command = Command::new(powershell());
        command
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg("(New-Object -ComObject WScript.Shell).Popup($env:JOBHELM_TEXT, 0, 'JobHelm', 48)")
            .env("JOBHELM_TEXT", text);
    } else {
        command = Command::new("notify-send");
        command.args(["--app-name=JobHelm", "--", "JobHelm", text]);
    }
    // There is nobody left to tell when even this fails.
    let _ = command.status();
}

/// Windows' own PowerShell. By its name alone, Windows would start a program
/// called that in the folder JobHelm is in, such as Downloads.
fn powershell() -> PathBuf {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(windows).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// Writes a file, making its folder first.
fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, content)
}

/// A word for the shell, whatever is in it.
fn shell_word(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

mod mac {
    use super::{ID, Path, PathBuf, Problem, Target, failed, fs, io, shell_word, write};
    use crate::Kind;

    const ICON: &[u8] = include_bytes!("../icons/jobhelm.icns");

    fn bundle(home: &Path) -> PathBuf {
        home.join("Applications/JobHelm.app")
    }

    pub(super) fn create(target: &Target, home: &Path) -> Result<(), Problem> {
        let bundle = bundle(home);
        if bundle.exists() && !is_ours(&bundle) {
            return Err(not_ours(&bundle));
        }
        // Built next to it and then moved, so that there is never half an app.
        let new = bundle.with_extension("app.new");
        let _ = fs::remove_dir_all(&new);
        build(target, &new).map_err(|error| failed(&error))?;
        let swap = || {
            if bundle.exists() {
                fs::remove_dir_all(&bundle)?;
            }
            fs::rename(&new, &bundle)
        };
        swap().map_err(|error| failed(&error))
    }

    pub(super) fn remove(home: &Path) -> Result<bool, Problem> {
        let bundle = bundle(home);
        if !bundle.exists() {
            return Ok(false);
        }
        if !is_ours(&bundle) {
            return Err(not_ours(&bundle));
        }
        fs::remove_dir_all(&bundle).map_err(|error| failed(&error))?;
        Ok(true)
    }

    fn is_ours(bundle: &Path) -> bool {
        fs::read_to_string(bundle.join("Contents/Info.plist"))
            .is_ok_and(|info| info.contains(&format!("<string>{ID}</string>")))
    }

    fn not_ours(bundle: &Path) -> Problem {
        Problem::new(
            Kind::Conflict,
            format!(
                "There is another app at {}. Move it away first.",
                bundle.display()
            ),
        )
    }

    fn build(target: &Target, bundle: &Path) -> io::Result<()> {
        let contents = bundle.join("Contents");
        write(&contents.join("Info.plist"), info().as_bytes())?;
        write(&contents.join("Resources/jobhelm.icns"), ICON)?;
        let starter = contents.join("MacOS/start-jobhelm");
        write(&starter, script(target).as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&starter, fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    }

    /// `LSUIElement` keeps it out of the Dock, where a program without a window
    /// would look frozen.
    fn info() -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>{ID}</string>
  <key>CFBundleName</key><string>JobHelm</string>
  <key>CFBundleDisplayName</key><string>JobHelm</string>
  <key>CFBundleExecutable</key><string>start-jobhelm</string>
  <key>CFBundleIconFile</key><string>jobhelm</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundleVersion</key><string>{version}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
"#,
            version = env!("CARGO_PKG_VERSION")
        )
    }

    pub(super) fn script(target: &Target) -> String {
        let program = shell_word(&target.program.display().to_string());
        let options = target.options.iter().fold(String::new(), |line, option| {
            line + " " + &shell_word(option)
        });
        format!(
            r#"#!/bin/sh
# Made by "jobhelm shortcut". Run that again if JobHelm moved.
program={program}
if [ ! -x "$program" ]; then
  exec /usr/bin/osascript -e 'display alert "JobHelm is not where it was" message "Install it again, and then open it from here."'
fi
exec "$program"{options} --background
"#
        )
    }
}

mod linux {
    use super::{ID, Path, PathBuf, Problem, Target, failed, fs, write};

    const ICON: &[u8] = include_bytes!("../icons/jobhelm.png");

    fn files(home: &Path) -> (PathBuf, PathBuf) {
        // Where the desktop looks, unless the user moved it.
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute() && folder.starts_with(home))
            .unwrap_or_else(|| home.join(".local/share"));
        (
            data.join(format!("applications/{ID}.desktop")),
            data.join(format!("icons/hicolor/512x512/apps/{ID}.png")),
        )
    }

    pub(super) fn create(target: &Target, home: &Path) -> Result<(), Problem> {
        let (entry, icon) = files(home);
        write(&icon, ICON)
            .and_then(|()| write(&entry, desktop_entry(target, &icon).as_bytes()))
            .map_err(|error| failed(&error))
    }

    pub(super) fn remove(home: &Path) -> Result<bool, Problem> {
        let (entry, icon) = files(home);
        let found = entry.exists();
        for file in [entry, icon] {
            if file.exists() {
                fs::remove_file(&file).map_err(|error| failed(&error))?;
            }
        }
        Ok(found)
    }

    pub(super) fn desktop_entry(target: &Target, icon: &Path) -> String {
        let command: Vec<String> = std::iter::once(target.program.display().to_string())
            .chain(target.options.iter().cloned())
            .map(|word| exec_word(&word))
            .collect();
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=JobHelm\n\
             Comment=Your whole job search in one free, private app\n\
             Exec={} --background\n\
             Icon={}\n\
             Terminal=false\n\
             Categories=Office;\n",
            command.join(" "),
            value(&icon.display().to_string()),
        )
    }

    /// A word of `Exec`, quoted as the desktop entry specification says. First
    /// for the command line, then for the file itself.
    fn exec_word(word: &str) -> String {
        let mut quoted = String::from("\"");
        for c in word.chars() {
            match c {
                '"' | '`' | '$' | '\\' => {
                    quoted.push('\\');
                    quoted.push(c);
                }
                '%' => quoted.push_str("%%"),
                c => quoted.push(c),
            }
        }
        quoted.push('"');
        value(&quoted)
    }

    fn value(text: &str) -> String {
        text.replace('\\', "\\\\").replace('\n', "\\n")
    }
}

mod windows {
    use super::{Command, Path, PathBuf, Problem, Target, failed, fs, io, write};

    const ICON: &[u8] = include_bytes!("../icons/jobhelm.ico");

    /// Windows' own way to make a shortcut (`WScript.Shell`), through
    /// PowerShell. Every value is passed as a variable, never as code.
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
         $s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:JOBHELM_LINK); \
         $s.TargetPath = $env:JOBHELM_PROGRAM; \
         $s.Arguments = $env:JOBHELM_ARGUMENTS; \
         $s.IconLocation = $env:JOBHELM_ICON; \
         $s.WindowStyle = 7; \
         $s.Description = 'Your whole job search in one free, private app'; \
         $s.Save()";

    fn files(home: &Path) -> (PathBuf, PathBuf) {
        let data = home.join("AppData");
        (
            data.join("Roaming/Microsoft/Windows/Start Menu/Programs/JobHelm.lnk"),
            data.join("Local/JobHelm/jobhelm.ico"),
        )
    }

    pub(super) fn create(target: &Target, home: &Path) -> Result<(), Problem> {
        let (link, icon) = files(home);
        let make = || -> io::Result<()> {
            write(&icon, ICON)?;
            if let Some(folder) = link.parent() {
                fs::create_dir_all(folder)?;
            }
            let done = Command::new(super::powershell())
                .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
                .env("JOBHELM_LINK", &link)
                .env("JOBHELM_PROGRAM", &target.program)
                .env("JOBHELM_ARGUMENTS", arguments(target))
                .env("JOBHELM_ICON", &icon)
                .output()?;
            if done.status.success() && link.exists() {
                return Ok(());
            }
            let said = String::from_utf8_lossy(&done.stderr);
            Err(io::Error::other(
                said.lines().next().unwrap_or("no reason given").to_owned(),
            ))
        };
        make().map_err(|error| failed(&error))
    }

    pub(super) fn remove(home: &Path) -> Result<bool, Problem> {
        let (link, icon) = files(home);
        let found = link.exists();
        for file in [link, icon] {
            if file.exists() {
                fs::remove_file(&file).map_err(|error| failed(&error))?;
            }
        }
        Ok(found)
    }

    /// Options as one line, each in quotes. A backslash before a quote would
    /// end the quoting early, so those are doubled.
    pub(super) fn arguments(target: &Target) -> String {
        let mut line = String::new();
        for option in &target.options {
            let ending = option.chars().rev().take_while(|c| *c == '\\').count();
            line.push('"');
            line.push_str(&option.replace('"', "\\\""));
            line.push_str(&"\\".repeat(ending));
            line.push_str("\" ");
        }
        line.push_str("--background");
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            program: "/home/o'neil $HOME/100% \"x\"/jobhelm".into(),
            options: vec!["--data-dir".into(), "/tmp/a b".into()],
        }
    }

    #[test]
    fn a_path_cannot_break_out_of_its_place() {
        let script = mac::script(&target());
        assert!(script.contains(r#"program='/home/o'\''neil $HOME/100% "x"/jobhelm'"#));
        assert!(script.contains("\"$program\" '--data-dir' '/tmp/a b' --background"));

        let entry = linux::desktop_entry(&target(), Path::new("/icons/j.png"));
        let expected = r#"Exec="/home/o'neil \\$HOME/100%% \\"x\\"/jobhelm" "--data-dir" "/tmp/a b" --background"#;
        assert!(entry.contains(expected), "{entry}");

        let folder = Target {
            options: vec![r"C:\My Data\".into()],
            ..target()
        };
        assert_eq!(
            windows::arguments(&folder),
            r#""C:\My Data\\" --background"#
        );
    }

    #[test]
    fn a_shortcut_is_made_moved_and_removed() {
        let home = tempfile::tempdir().unwrap();
        let first = Target {
            program: home.path().join("old/jobhelm"),
            options: Vec::new(),
        };
        let second = Target {
            program: home.path().join("new/jobhelm"),
            options: Vec::new(),
        };
        create(&first, home.path()).unwrap();
        create(&second, home.path()).unwrap();
        create(&second, home.path()).unwrap();
        if cfg!(target_os = "macos") {
            let app = home.path().join("Applications/JobHelm.app/Contents");
            let script = fs::read_to_string(app.join("MacOS/start-jobhelm")).unwrap();
            assert!(script.contains("new/jobhelm") && !script.contains("old/jobhelm"));
            let info = fs::read_to_string(app.join("Info.plist")).unwrap();
            assert!(info.contains(env!("CARGO_PKG_VERSION")));
            assert!(app.join("Resources/jobhelm.icns").exists());
            let beside = fs::read_dir(home.path().join("Applications")).unwrap();
            assert_eq!(beside.count(), 1, "nothing is left over");
        }
        assert!(remove(home.path()).unwrap().contains("gone"));
        assert!(remove(home.path()).unwrap().contains("no shortcut"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn another_app_with_the_same_name_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let other = home.path().join("Applications/JobHelm.app/Contents");
        write(
            &other.join("Info.plist"),
            b"<string>com.example.other</string>",
        )
        .unwrap();
        assert!(create(&target(), home.path()).is_err());
        assert!(remove(home.path()).is_err());
        assert!(other.join("Info.plist").exists());
    }
}
