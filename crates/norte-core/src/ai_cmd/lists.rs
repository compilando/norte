//! The fixed lists that classify an assistant's command (ADR 0201). Data,
//! not behaviour: every entry has a row in `classify`'s table test, and a
//! program in none of them is "other" — it asks, and may be granted.

/// Programs whose first argument is a subcommand: the program is the first
/// two words (`git commit`), so "always" for one is not "always" for all.
pub(crate) const SUBCOMMAND: &[&str] = &[
    "apt",
    "apt-get",
    "brew",
    "cargo",
    "dnf",
    "docker",
    "flatpak",
    "gh",
    "git",
    "go",
    "just",
    "kubectl",
    "npm",
    "pacman",
    "pip",
    "pip3",
    "pnpm",
    "podman",
    "poetry",
    "rustup",
    "snap",
    "systemctl",
    "uv",
    "yarn",
    "yum",
];

/// Words that run what follows them: skipped to find the program.
pub(crate) const WRAPPERS: &[&str] = &[
    "builtin", "command", "env", "exec", "nice", "nohup", "stdbuf", "time", "timeout",
];

/// Asks every time, never "always": deletes, overwrites, escalates, kills,
/// formats, or runs code from somewhere the card does not show.
pub(crate) const DANGEROUS: &[&str] = &[
    ".", "chgrp", "chown", "crontab", "dd", "doas", "eval", "fdisk", "halt", "kill", "killall",
    "mkswap", "mount", "parted", "pkexec", "pkill", "poweroff", "reboot", "rm", "rmdir", "shred",
    "shutdown", "source", "su", "sudo", "tee", "truncate", "umount", "unlink", "wipefs", "xargs",
];

/// Prefixes of programs that are all dangerous (`mkfs.ext4`).
pub(crate) const DANGEROUS_PREFIXES: &[&str] = &["mkfs"];

/// A program that is dangerous only with one of these arguments.
pub(crate) const DANGEROUS_FLAGS: &[(&str, &[&str])] = &[
    ("chmod", &["-R", "--recursive"]),
    (
        "find",
        &[
            "-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf",
            "-fls",
        ],
    ),
    ("sed", &["-i", "--in-place"]),
    ("perl", &["-i", "-pi"]),
    ("rsync", &["--delete", "--remove-source-files"]),
    ("ln", &["-f", "--force"]),
    ("git clean", &[]),
    ("git reset", &["--hard"]),
    ("git push", &["-f", "--force", "--force-with-lease"]),
];

/// Overwrite their target unless told not to (`-n`, `--no-clobber`).
pub(crate) const CLOBBERS: &[&str] = &["cp", "mv"];

/// Shell keywords: a compound command this classifier does not follow.
pub(crate) const KEYWORDS: &[&str] = &[
    "!", "[[", "{", "}", "case", "do", "done", "elif", "else", "esac", "fi", "for", "function",
    "if", "select", "then", "until", "while",
];

/// Prints names, sizes, dates, digests or system state, never a file's
/// content: runs without asking when its paths stay in the panes.
pub(crate) const METADATA: &[&str] = &[
    "b2sum",
    "basename",
    "cksum",
    "date",
    "df",
    "dirname",
    "du",
    "echo",
    "false",
    "file",
    "find",
    "findmnt",
    "free",
    "git branch",
    "git status",
    "groups",
    "hostname",
    "id",
    "ls",
    "lsblk",
    "md5sum",
    "nproc",
    "printf",
    "pwd",
    "readlink",
    "realpath",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "sleep",
    "stat",
    "test",
    "tree",
    "true",
    "uname",
    "uptime",
    "wc",
    "which",
    "whereis",
    "whoami",
];

/// Prints file content, or runs code that may: asks every time, never
/// "always" — a standing grant would be a way round ADR 0200's consent.
pub(crate) const CONTENT: &[&str] = &[
    "ag",
    "awk",
    "base64",
    "bash",
    "bun",
    "bzcat",
    "cat",
    "cmp",
    "column",
    "cut",
    "dash",
    "deno",
    "diff",
    "egrep",
    "fgrep",
    "fish",
    "gawk",
    "git diff",
    "git log",
    "git show",
    "grep",
    "head",
    "hexdump",
    "jq",
    "ksh",
    "less",
    "lua",
    "more",
    "mysql",
    "nl",
    "node",
    "od",
    "pandoc",
    "pdftotext",
    "perl",
    "php",
    "psql",
    "python",
    "python3",
    "rg",
    "ruby",
    "sed",
    "sh",
    "sort",
    "sqlite3",
    "strings",
    "tac",
    "tail",
    "uniq",
    "xxd",
    "xzcat",
    "yq",
    "zcat",
    "zgrep",
    "zsh",
];

/// Run their standard input as code when given no script: fed by a pipe,
/// they run whatever the previous command printed.
pub(crate) const SHELLS: &[&str] = &[
    "bash", "dash", "fish", "ksh", "node", "perl", "php", "python", "python3", "ruby", "sh", "zsh",
];

/// Need a terminal: handed to the reader in a tab, never run here.
pub(crate) const INTERACTIVE: &[&str] = &[
    "btop", "emacs", "htop", "less", "man", "more", "nano", "nvim", "top", "vi", "vim", "watch",
];

/// Need a terminal when given no arguments (a REPL, a login shell).
pub(crate) const INTERACTIVE_BARE: &[&str] = &[
    "bash", "irb", "mysql", "node", "psql", "python", "python3", "sh", "sqlite3", "zsh",
];
