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

/// Words that run what follows them: skipped to find the program. Given an
/// option (`env -S`, `exec -a`, `time -o`) or a `VAR=value`, they may run
/// something else or write a file, and the command is dangerous.
pub(crate) const WRAPPERS: &[&str] = &[
    "builtin", "command", "env", "exec", "nice", "nohup", "stdbuf", "time", "timeout",
];

/// Asks every time, never "always": deletes, overwrites, escalates, kills,
/// formats, or runs code from somewhere the card does not show — including
/// a program that runs another one named in its arguments, which a grant
/// for it would cover too. Also the builtins that change what or where the
/// next parts of the line run (`cd`, `export`, `set`, `alias`, `trap`…): a
/// later part would run elsewhere than it was judged, or as something else.
pub(crate) const DANGEROUS: &[&str] = &[
    ".",
    "alias",
    "at",
    "batch",
    "bunx",
    "busybox",
    "bwrap",
    "cd",
    "chgrp",
    "chown",
    "chroot",
    "chrt",
    "crontab",
    "dbus-run-session",
    "dd",
    "declare",
    "doas",
    "eval",
    "expect",
    "export",
    "fakeroot",
    "fdisk",
    "firejail",
    "flock",
    "gdb",
    "halt",
    "ionice",
    "kill",
    "killall",
    "local",
    "ltrace",
    "mkswap",
    "mount",
    "npx",
    "nsenter",
    "parallel",
    "parted",
    "pipx",
    "pkexec",
    "pkill",
    "pnpx",
    "popd",
    "poweroff",
    "proot",
    "pushd",
    "readonly",
    "reboot",
    "rm",
    "rmdir",
    "run0",
    "runuser",
    "screen",
    "script",
    "set",
    "setpriv",
    "setsid",
    "sg",
    "shopt",
    "shred",
    "shutdown",
    "source",
    "ssh",
    "strace",
    "su",
    "sudo",
    "systemd-run",
    "taskset",
    "tee",
    "tmux",
    "toybox",
    "trap",
    "truncate",
    "typeset",
    "umount",
    "unlink",
    "unset",
    "unshare",
    "uvx",
    "wipefs",
    "xargs",
    "xvfb-run",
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
/// content: runs without asking when its paths stay in the panes and every
/// option is one [`METADATA_FLAGS`] allows it.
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
    // Not `file`: it prints the titles, authors and comments a document
    // carries. Not `git status`: it runs `core.fsmonitor` and filters a
    // repository's own config names.
    "find",
    "findmnt",
    "free",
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
    "tree",
    "true",
    "uname",
    "uptime",
    "wc",
    "which",
    "whereis",
    "whoami",
];

/// The options a metadata program may take and still run without asking:
/// (program, short flags, short flags whose value is a number, long flags —
/// one ending in `=` takes a number). An ALLOWLIST: an option that reads a
/// list of files (`--files0-from`), writes one (`tree -o`) or sets the
/// clock (`date -s`) is simply not in it. A program missing here takes no
/// option. `find` has its own table.
pub(crate) const METADATA_FLAGS: &[(&str, &str, &str, &[&str])] = &[
    ("b2sum", "bt", "", &["--tag"]),
    ("basename", "az", "", &[]),
    ("date", "uR", "", &["--utc"]),
    (
        "df",
        "hHTilkaP",
        "",
        &[
            "--human-readable",
            "--si",
            "--print-type",
            "--inodes",
            "--local",
            "--all",
        ],
    ),
    ("dirname", "z", "", &[]),
    (
        "du",
        "ahcsSxkmb",
        "d",
        &[
            "--all",
            "--human-readable",
            "--summarize",
            "--total",
            "--si",
            "--one-file-system",
            "--apparent-size",
            "--bytes",
            "--max-depth=",
        ],
    ),
    ("echo", "neE", "", &[]),
    ("findmnt", "lnrDA", "", &["--list", "--real", "--df"]),
    ("free", "hmgkbtw", "", &["--human", "--total", "--wide"]),
    ("id", "ugnrG", "", &[]),
    (
        "ls",
        "aAlhrRtSs1dFignoGUuvXcp",
        "",
        &[
            "--all",
            "--almost-all",
            "--human-readable",
            "--recursive",
            "--reverse",
            "--size",
            "--directory",
            "--classify",
            "--inode",
            "--numeric-uid-gid",
            "--si",
            "--full-time",
            "--group-directories-first",
        ],
    ),
    (
        "lsblk",
        "afplbnd",
        "",
        &["--all", "--fs", "--paths", "--list", "--bytes", "--nodeps"],
    ),
    ("md5sum", "bt", "", &["--tag"]),
    ("pwd", "LP", "", &[]),
    ("readlink", "femsn", "", &["--canonicalize"]),
    ("realpath", "emsLP", "", &[]),
    ("sha1sum", "bt", "", &["--tag"]),
    ("sha256sum", "bt", "", &["--tag"]),
    ("sha512sum", "bt", "", &["--tag"]),
    (
        "stat",
        "Lft",
        "",
        &["--dereference", "--file-system", "--terse"],
    ),
    (
        "tree",
        "adfhsDpugFC",
        "L",
        &["--du", "--dirsfirst", "--noreport"],
    ),
    ("uname", "asnrvmpio", "", &["--all"]),
    ("uptime", "ps", "", &["--pretty", "--since"]),
    (
        "wc",
        "lwcmL",
        "",
        &[
            "--lines",
            "--words",
            "--bytes",
            "--chars",
            "--max-line-length",
        ],
    ),
    ("which", "a", "", &[]),
    ("whereis", "bmsu", "", &[]),
];

/// Metadata programs that take no operand: `hostname x` sets the name.
pub(crate) const NO_OPERANDS: &[&str] = &["hostname", "nproc", "pwd", "uptime", "whoami"];

/// `find`'s expression, as far as it may go without asking: primaries
/// followed by one value (none is a path, but `-newer`'s, checked as one)…
pub(crate) const FIND_VALUED: &[&str] = &[
    "-amin",
    "-atime",
    "-cmin",
    "-ctime",
    "-group",
    "-iname",
    "-ipath",
    "-iregex",
    "-links",
    "-maxdepth",
    "-mindepth",
    "-mmin",
    "-mtime",
    "-name",
    "-newer",
    "-path",
    "-perm",
    "-printf",
    "-regex",
    "-size",
    "-type",
    "-user",
];

/// …and the ones that stand alone. No `-L` (it follows links out of the
/// panes), and nothing that runs, deletes or writes.
pub(crate) const FIND_BARE: &[&str] = &[
    "!",
    "(",
    ")",
    "-a",
    "-and",
    "-depth",
    "-empty",
    "-executable",
    "-false",
    "-ls",
    "-mount",
    "-not",
    "-o",
    "-or",
    "-print",
    "-print0",
    "-prune",
    "-readable",
    "-true",
    "-writable",
    "-xdev",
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
    "file",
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
