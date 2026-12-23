//! Takes the player out of a text before it is written: user and host name, home and other folders (diag.md "Crash report").
//!
//! Every absolute path is shortened, known folder or not, so a folder nobody named still loses its front. It rather cuts
//! too much than too little. No indexing that can panic: this runs inside the panic hook.

use std::path::Path;

/// Names that say nothing about a person: replacing them would only spoil the text.
const NOBODY: &[&str] = &["root", "user", "admin", "administrator", "default", "public", "guest", "player", "home"];
/// Folders that hold one folder per person.
const PEOPLE: &[&str] = &["users", "home", "documents and settings"];
// tunables: const (format: a shorter name is too likely an ordinary word)
const NAME_LEN: usize = 3;
// tunables: const (format: how far a folder name with spaces is followed)
const SPACED_NAME_LEN: usize = 64;

struct Folder {
    /// `/` separators, lower case, no trailing one.
    path: Vec<char>,
    label: String,
    tail: Tail,
}

/// What is kept of a path below a known folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tail {
    /// All of it: the program's own files.
    Whole,
    /// The last two parts (or from the crate folder on, for source paths).
    Short,
    /// None: names the player typed (saves).
    Nothing,
}

/// The names and folders to take out. [`Scrub::of_this_machine`], then the host's own folders.
#[derive(Default)]
pub struct Scrub {
    folders: Vec<Folder>,
    names: Vec<Vec<char>>,
}

impl Scrub {
    /// The home, temp, program and current folders, the user name and the host name.
    pub fn of_this_machine() -> Self {
        let mut s = Self::default();
        for var in ["USERNAME", "USER", "LOGNAME", "COMPUTERNAME", "HOSTNAME"] {
            if let Some(name) = std::env::var_os(var) {
                s.name(&name.to_string_lossy());
            }
        }
        #[cfg(unix)]
        for file in ["/etc/hostname", "/proc/sys/kernel/hostname"] {
            if let Ok(name) = std::fs::read_to_string(file) {
                s.name(name.trim());
            }
        }
        for var in ["USERPROFILE", "HOME"] {
            if let Some(home) = std::env::var_os(var) {
                s.home(Path::new(&home));
            }
        }
        if let Some(dir) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
            s.folder(dir, "<install>", Tail::Whole);
        }
        s.folder(&std::env::temp_dir(), "<temp>", Tail::Short);
        if let Ok(dir) = std::env::current_dir() {
            s.folder(&dir, "<folder>", Tail::Short);
        }
        s
    }

    /// A home folder: its own name is a user name too.
    pub fn home(&mut self, path: &Path) {
        self.folder(path, "<home>", Tail::Short);
        if let Some(name) = path.to_string_lossy().rsplit(['/', '\\']).find(|p| !p.is_empty()) {
            self.name(name);
        }
    }

    /// A user or host name, taken out wherever it stands as a word.
    pub fn name(&mut self, name: &str) {
        let name: Vec<char> = name.trim().chars().map(lower).collect();
        let text: String = name.iter().collect();
        if name.len() >= NAME_LEN && !NOBODY.contains(&text.as_str()) && !self.names.contains(&name) {
            self.names.push(name);
            self.names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        }
    }

    /// A folder written as `label`. The first label of a folder stays.
    pub fn folder(&mut self, path: &Path, label: &str, tail: Tail) {
        let text = path.to_string_lossy().replace('\\', "/");
        let text = text.strip_prefix("//?/").unwrap_or(&text).trim_end_matches('/').to_owned();
        let path: Vec<char> = text.chars().map(lower).collect();
        // `/` and `C:` are no folder of anyone.
        if path.len() > 2 && !self.folders.iter().any(|f| f.path == path) {
            self.folders.push(Folder { path, label: label.to_owned(), tail });
            self.folders.sort_by_key(|f| std::cmp::Reverse(f.path.len()));
        }
    }

    /// `text` without them.
    pub fn clean(&self, text: &str) -> String {
        self.without_names(&self.without_paths(&text.chars().collect::<Vec<_>>()))
    }

    fn without_paths(&self, t: &[char]) -> Vec<char> {
        let mut out: Vec<char> = Vec::with_capacity(t.len());
        let mut i = 0;
        while let Some(&c) = t.get(i) {
            let prev = i.checked_sub(1).and_then(|p| t.get(p)).copied();
            if let Some((text, end)) = self.path_at(t, i, prev) {
                out.extend(text.chars());
                i = end.max(i + 1);
            } else {
                out.push(c);
                i += 1;
            }
        }
        out
    }

    /// The absolute path that starts at `i`: what to write for it, and where it ends.
    fn path_at(&self, t: &[char], i: usize, prev: Option<char>) -> Option<(String, usize)> {
        if prev.is_some_and(|p| p.is_alphanumeric() || matches!(p, '_' | '-' | '.' | '>' | '~') || (p == ':' && !is_sep(at(t, i)))) {
            return None;
        }
        let mut start = i;
        let run = seps(t, i);
        // `\\?\` (doubled in `{:?}` text): the path follows. `UNC\` after it is an ordinary first part.
        if run >= 2 && at(t, i + run) == '?' && is_sep(at(t, i + run + 1)) {
            start = i + run + 1 + seps(t, i + run + 1);
        }
        let run = seps(t, start);
        let web = prev == Some(':') && run >= 2 && !ends_with_file(t, i);
        if web {
            // `https://host/page` is an address, not a folder: left as it is, up to its end.
            let end = (i..t.len()).find(|&k| at(t, k).is_whitespace() || at(t, k) == '"').unwrap_or(t.len());
            return Some((t.get(i..end)?.iter().collect(), end));
        }
        let drive = at(t, start).is_ascii_alphabetic() && at(t, start + 1) == ':' && is_sep(at(t, start + 2));
        if prev == Some(':') && !drive && run >= 3 && at(t, start + run + 1) == ':' {
            return Some(("/".into(), start + run)); // `file:///C:/..`: the drive path follows
        }
        if let Some((folder, end)) = self.folders.iter().find_map(|f| Some((f, matches(t, start, &f.path)?))) {
            let (parts, end) = parts(t, end);
            let whole: Vec<&str> = parts.iter().map(String::as_str).collect();
            if let Some(source) = library_source(&whole) {
                return Some((source, end));
            }
            let kept = match folder.tail {
                Tail::Whole => whole,
                Tail::Short => short(&whole).to_vec(),
                Tail::Nothing => Vec::new(),
            };
            return Some((join(&folder.label, &kept), end));
        }
        if !drive && run == 0 && start == i {
            return None;
        }
        let (parts, end) = parts(t, if drive { start + 2 } else { start });
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let person = parts.iter().position(|p| PEOPLE.contains(&p.to_lowercase().as_str())).filter(|p| p + 1 < parts.len());
        // `/help`, `a / b`, `\n`: no folder. A lone `\` starts a path only below the people's folder.
        let share = run >= 2 && at(t, start) == '\\';
        if !drive && !share && start == i && person.is_none() && (parts.len() < 2 || at(t, i) == '\\') {
            return None;
        }
        if let Some(source) = library_source(&parts) {
            return Some((source, end));
        }
        Some(match person {
            Some(p) => join("<user folder>", short(parts.get(p + 2..).unwrap_or_default())),
            None => join("<path>", short(&parts)),
        })
        .map(|text| (text, end))
    }

    fn without_names(&self, t: &[char]) -> String {
        let mut out = String::with_capacity(t.len());
        let mut i = 0;
        while let Some(&c) = t.get(i) {
            let word_start = i.checked_sub(1).and_then(|p| t.get(p)).is_none_or(|p| !p.is_alphanumeric());
            let hit = self.names.iter().find(|n| {
                word_start && n.iter().enumerate().all(|(k, &want)| lower(at(t, i + k)) == want) && !at(t, i + n.len()).is_alphanumeric()
            });
            if let Some(name) = hit {
                out.push_str("<user>");
                i += name.len();
            } else {
                out.push(c);
                i += 1;
            }
        }
        out
    }
}

fn at(t: &[char], i: usize) -> char {
    t.get(i).copied().unwrap_or('\0')
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn is_sep(c: char) -> bool {
    matches!(c, '/' | '\\')
}

fn seps(t: &[char], i: usize) -> usize {
    (i..t.len()).take_while(|&k| is_sep(at(t, k))).count()
}

fn ends_with_file(t: &[char], i: usize) -> bool {
    let start = i.saturating_sub("file:".len());
    t.get(start..i).is_some_and(|s| s.iter().collect::<String>().eq_ignore_ascii_case("file:"))
}

/// Where the known `path` ends in the text at `i`: any separators for `/`, any case, whole last part.
fn matches(t: &[char], mut i: usize, path: &[char]) -> Option<usize> {
    for &want in path {
        if want == '/' {
            let n = seps(t, i);
            // `//server` in the path is one run in the text.
            if n == 0 && !is_sep(at(t, i.wrapping_sub(1))) {
                return None;
            }
            i += n;
        } else if lower(at(t, i)) == want {
            i += 1;
        } else {
            return None;
        }
    }
    (!at(t, i).is_alphanumeric() && !matches!(at(t, i), '_' | '-')).then_some(i)
}

/// The parts of the path that goes on at `i`, and where it ends.
fn parts(t: &[char], mut i: usize) -> (Vec<String>, usize) {
    let mut parts = Vec::new();
    loop {
        let n = seps(t, i);
        if n == 0 {
            return (parts, i);
        }
        let start = i + n;
        i = start;
        while i < t.len() && goes_on(t, i) {
            i += 1;
        }
        if i == start {
            return (parts, i);
        }
        parts.push(t.get(start..i).unwrap_or_default().iter().collect());
    }
}

/// Whether the character at `i` still belongs to a file or folder name.
fn goes_on(t: &[char], i: usize) -> bool {
    let next = at(t, i + 1);
    match at(t, i) {
        '\0' | '\n' | '\r' | '\t' | '"' | '`' | '<' | '>' | '|' | '*' | '?' | ':' | '/' | '\\' => false,
        '\'' => next.is_alphanumeric(),
        ',' | ';' => !next.is_whitespace() && next != '\0',
        ')' | ']' | '}' => is_sep(next),
        // A name with spaces: only when a separator still follows it.
        ' ' => {
            let end = (i + 1..i + SPACED_NAME_LEN).find(|&k| is_sep(at(t, k)) || matches!(at(t, k), '\0' | '\n' | '\r' | '\t' | '"' | '`' | '<' | '>' | '|' | ':'));
            end.is_some_and(|k| is_sep(at(t, k)) && at(t, k - 1) != ' ')
        }
        _ => true,
    }
}

/// Source of a crate or of the standard library, without the folder it was built in.
fn library_source(parts: &[&str]) -> Option<String> {
    let find = |name: &str| parts.iter().position(|p| *p == name);
    if let Some(r) = find("registry").filter(|r| parts.get(r + 1) == Some(&"src")) {
        return Some(join("<registry>", parts.get(r + 3..)?));
    }
    find("rustc").or_else(|| find("rustlib")).map(|r| join("<rust>", parts.get(r + 2..).unwrap_or_default()))
}

/// The part of a path worth keeping: a source file from its crate on, else the last two parts.
fn short<'a, 'b>(parts: &'a [&'b str]) -> &'a [&'b str] {
    let from = if let Some(c) = parts.iter().rposition(|p| *p == "crates") {
        c + 1
    } else if let Some(s) = parts.iter().rposition(|p| *p == "src") {
        s
    } else {
        parts.len().saturating_sub(2)
    };
    parts.get(from..).unwrap_or_default()
}

fn join(label: &str, parts: &[&str]) -> String {
    let mut s = label.to_owned();
    for p in parts {
        s.push('/');
        s.push_str(p);
    }
    s
}
