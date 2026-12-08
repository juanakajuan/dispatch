//! Where the person who looks at dispatch sits, when dispatch runs in a
//! herdr-core terminal. A herdr app on another machine reaches this core with
//! `ssh <host> hc connect`, so it shows here as a `herdr-core connect` (or
//! `hc connect`) process under an sshd session. hc has no call that names a
//! viewer's machine or opens a URL there, so the process table is the only
//! sign.

use crate::proc;
use std::collections::HashMap;
use std::path::Path;

/// Where the screen is, as far as dispatch can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    /// No herdr app on another machine is connected: a browser opened here
    /// shows on this machine's screen.
    Local,
    /// A herdr app on another machine is connected to this core.
    RemoteHerdrApp,
}

/// Looks at this machine's processes right now. A failed `ps` reads as
/// `Local`: `o` then opens a browser here, as it did before.
pub fn find(cwd: &Path) -> Viewer {
    let table = proc::run("ps", ["-A", "-ww", "-o", "pid=,ppid=,args="], cwd);
    if table.is_ok_and(|t| remote_connect_in(&t)) { Viewer::RemoteHerdrApp } else { Viewer::Local }
}

/// `table` is `ps -o pid=,ppid=,args=` output.
fn remote_connect_in(table: &str) -> bool {
    let procs: HashMap<u32, (u32, &str)> = table
        .lines()
        .filter_map(|line| {
            let (own, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (parent, args) = rest.trim_start().split_once(char::is_whitespace).unwrap_or((rest.trim(), ""));
            Some((own.parse().ok()?, (parent.parse().ok()?, args.trim())))
        })
        .collect();
    procs.values().filter(|(_, args)| is_hc_connect(args)).any(|&(ppid, _)| under_sshd(&procs, ppid))
}

/// The binary's path may hold spaces (`Herdr Core.app`), so only the last
/// word is the subcommand.
fn is_hc_connect(args: &str) -> bool {
    let Some(program) = args.strip_suffix(" connect") else { return false };
    let name = program.trim_end().rsplit('/').next().unwrap_or(program);
    name == "hc" || name == "herdr-core"
}

/// Walks up from `pid`. The hop cap ends a loop that a table read while
/// processes come and go could hold.
fn under_sshd(procs: &HashMap<u32, (u32, &str)>, mut pid: u32) -> bool {
    for _ in 0..64 {
        let Some(&(parent, args)) = procs.get(&pid) else { return false };
        if args.starts_with("sshd") {
            return true;
        }
        pid = parent;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed from a Mac whose core a herdr app on a PC was connected to.
    const REMOTE: &str = "    1     0 /sbin/launchd
 1174     1 /Users/me/.local/bin/herdr-core serve
 1222  1174 /Users/me/.local/share/herdr-core/active/Herdr Core.app/Contents/MacOS/herdr-core hold --socket /s.sock
98100     1 sshd-session: me [postauth]
98150 98100 sshd-session: me@notty
98151 98150 /Users/me/.local/bin/herdr-core connect
40961  1222 claude Implement GitHub issue #173
";

    #[test]
    fn a_connect_under_sshd_is_a_remote_app() {
        assert!(remote_connect_in(REMOTE));
    }

    #[test]
    fn a_linux_sshd_and_a_bare_hc_count_too() {
        assert!(remote_connect_in("  10     1 sshd: me@notty\n  11    10 bash -c hc connect\n  12    11 hc connect\n"));
    }

    #[test]
    fn no_connect_or_one_outside_ssh_is_local() {
        let local = REMOTE.lines().filter(|l| !l.contains("connect")).collect::<Vec<_>>().join("\n");
        assert!(!remote_connect_in(&local), "only the local app, which talks to the socket");
        assert!(!remote_connect_in("  20     1 /usr/bin/login\n  21    20 /Users/me/.local/bin/herdr-core connect\n"));
        assert!(!remote_connect_in("  10     1 sshd: me@notty\n  11    10 vim notes-about-hc connect\n"));
    }

    #[test]
    fn a_parent_loop_ends() {
        assert!(!remote_connect_in("  5     6 hc connect\n  6     5 zsh\n"));
    }

    #[test]
    fn asks_ps_for_every_process_with_full_args() {
        proc::fake::install(|_| Ok(REMOTE.to_string()));
        assert_eq!(find(Path::new("/r")), Viewer::RemoteHerdrApp);
        assert_eq!(proc::fake::calls(), ["ps -A -ww -o pid=,ppid=,args="]);
        proc::fake::install(|_| Err(proc::fake::fail("ps", 1, "no ps")));
        assert_eq!(find(Path::new("/r")), Viewer::Local);
    }
}
