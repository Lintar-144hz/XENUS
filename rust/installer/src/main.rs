//! XENUS Native Installation Manager.
//!
//! Installs the runtime, resources and (optionally) development files into a
//! standard Linux prefix, writes a checksummed manifest, and removes only the
//! files recorded in that manifest.  It never writes to a user's config,
//! cache or data directories and never runs a daemon.

use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAGIC: &str = "XENUS-INSTALL-MANIFEST\t1";
const MANIFEST_NAME: &str = ".install-manifest";
const README_DOCS: &[&str] = &[
    "README.md",
    "LICENSE",
    "docs/INSTALL.md",
    "docs/RUNNER.md",
    "docs/XFCE_REFERENCE.md",
    "docs/UCORE.md",
    "docs/BIOS.md",
    "docs/XENUS_APP_API.md",
];

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/* ------------------------------------------------------------------ errors */

type Result<T> = std::result::Result<T, String>;

fn fail<T>(msg: impl Into<String>) -> Result<T> {
    Err(msg.into())
}

/* --------------------------------------------------------------- arguments */

struct Options {
    command: String,
    source: PathBuf,
    prefix: PathBuf,
    destdir: PathBuf,
    bindir: PathBuf,
    libdir: PathBuf,
    includedir: PathBuf,
    sharedir: PathBuf,
    with_dev: bool,
    force: bool,
    dry_run: bool,
    app_lib: PathBuf,
    ucore_lib: PathBuf,
}

impl Default for Options {
    fn default() -> Self {
        let prefix = PathBuf::from("/usr");
        Self {
            command: String::new(),
            source: PathBuf::from("."),
            prefix: prefix.clone(),
            destdir: PathBuf::new(),
            bindir: prefix.join("bin"),
            libdir: prefix.join("lib"),
            includedir: prefix.join("include"),
            sharedir: prefix.join("share/xenus"),
            with_dev: true,
            force: false,
            dry_run: false,
            app_lib: PathBuf::from("build/libxenusapp.a"),
            ucore_lib: PathBuf::from("rust/ucore/target/release/libxenus_ucore.a"),
        }
    }
}

fn usage() {
    println!(
        "XENUS Native Installation Manager {VERSION}\n\
         usage: xenus-installer <install|uninstall|status|verify|repair> [options]\n\n\
         install      install XENUS and write a safe uninstall manifest\n\
         uninstall    remove only files recorded in the manifest\n\
         status       show the installed manifest\n\
         verify       check recorded files for missing or modified content\n\
         repair       re-copy owned files from the source tree\n\n\
         options:\n\
           --source DIR       source/build tree (default: .)\n\
           --prefix DIR       install prefix (default: /usr)\n\
           --destdir DIR      staging root, e.g. /tmp/stage (default: empty)\n\
           --bindir DIR       binary directory (default: PREFIX/bin)\n\
           --libdir DIR       library directory (default: PREFIX/lib)\n\
           --includedir DIR   header directory (default: PREFIX/include)\n\
           --sharedir DIR     resource directory (default: PREFIX/share/xenus)\n\
           --no-dev           skip headers and static libraries\n\
           --app-lib FILE     libxenusapp.a path\n\
           --ucore-lib FILE   libxenus_ucore.a path\n\
           --force            uninstall modified files too\n\
           --dry-run          print actions without changing the filesystem\n\
           -h, --help         show this help\n\n\
         The default prefix puts the command at /usr/bin/xenus.  User files\n\
         under ~/.config, ~/.local/share and ~/.cache are never touched."
    );
}

fn parse_args() -> Result<Option<Options>> {
    let args: Vec<String> = env::args().collect();
    let mut opts = Options::default();
    let mut i = 1usize;

    if args.len() <= 1 {
        usage();
        return Ok(None);
    }

    while i < args.len() {
        let arg = &args[i];
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (arg.as_str(), None),
        };

        match name {
            "-h" | "--help" => {
                usage();
                return Ok(None);
            }
            "--source" | "--prefix" | "--destdir" | "--bindir" | "--libdir"
            | "--includedir" | "--sharedir" | "--app-lib" | "--ucore-lib" => {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        if i >= args.len() {
                            return fail(format!("{name} needs a value"));
                        }
                        args[i].clone()
                    }
                };
                match name {
                    "--source" => opts.source = PathBuf::from(value),
                    "--prefix" => opts.prefix = PathBuf::from(value),
                    "--destdir" => opts.destdir = PathBuf::from(value),
                    "--bindir" => opts.bindir = PathBuf::from(value),
                    "--libdir" => opts.libdir = PathBuf::from(value),
                    "--includedir" => opts.includedir = PathBuf::from(value),
                    "--sharedir" => opts.sharedir = PathBuf::from(value),
                    "--app-lib" => opts.app_lib = PathBuf::from(value),
                    "--ucore-lib" => opts.ucore_lib = PathBuf::from(value),
                    _ => unreachable!(),
                }
            }
            "--no-dev" => opts.with_dev = false,
            "--force" => opts.force = true,
            "--dry-run" => opts.dry_run = true,
            _ if name.starts_with('-') => return fail(format!("unknown option: {name}")),
            _ => {
                if !opts.command.is_empty() {
                    return fail(format!("unexpected argument: {arg}"));
                }
                opts.command = arg.clone();
            }
        }
        i += 1;
    }

    if opts.command.is_empty() {
        return fail("missing install, uninstall or status command");
    }
    Ok(Some(opts))
}

/* -------------------------------------------------------------------- paths */

fn absolute(path: &Path, label: &str) -> Result<PathBuf> {
    if !path.is_absolute() {
        return fail(format!("{label} must be absolute: {}", path.display()));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir | Component::CurDir) {
            return fail(format!("{label} must not contain . or ..: {}", path.display()));
        }
    }
    Ok(path.to_path_buf())
}

fn is_user_data(path: &Path) -> bool {
    let Some(home) = env::var_os("HOME") else {
        return false;
    };
    let home = PathBuf::from(home);
    if path == home {
        return true;
    }
    [".config", ".local/share", ".cache"]
        .iter()
        .any(|sub| path.starts_with(home.join(sub)))
}

fn checked_destination(path: &Path) -> Result<()> {
    if is_user_data(path) {
        return fail(format!(
            "refusing to touch user data path: {}",
            path.display()
        ));
    }
    Ok(())
}

struct Layout {
    prefix: PathBuf,
    bindir: PathBuf,
    libdir: PathBuf,
    includedir: PathBuf,
    sharedir: PathBuf,
    destdir: PathBuf,
}

impl Layout {
    fn from_options(opts: &Options) -> Result<Self> {
        let prefix = absolute(&opts.prefix, "prefix")?;
        let bindir = absolute(&opts.bindir, "bindir")?;
        let libdir = absolute(&opts.libdir, "libdir")?;
        let includedir = absolute(&opts.includedir, "includedir")?;
        let sharedir = absolute(&opts.sharedir, "sharedir")?;
        let destdir = if opts.destdir.as_os_str().is_empty() {
            PathBuf::new()
        } else {
            absolute(&opts.destdir, "destdir")?
        };
        Ok(Self {
            prefix,
            bindir,
            libdir,
            includedir,
            sharedir,
            destdir,
        })
    }

    fn resolve(&self, logical: &Path) -> PathBuf {
        if self.destdir.as_os_str().is_empty() {
            logical.to_path_buf()
        } else {
            match logical.strip_prefix("/") {
                Ok(rel) => self.destdir.join(rel),
                Err(_) => self.destdir.join(logical),
            }
        }
    }

    fn manifest_logical(&self) -> PathBuf {
        self.sharedir.join(MANIFEST_NAME)
    }

    fn roots(&self) -> Vec<PathBuf> {
        vec![
            self.prefix.clone(),
            self.bindir.clone(),
            self.libdir.clone(),
            self.includedir.clone(),
            self.sharedir.clone(),
        ]
    }
}

fn logical_string(path: &Path, label: &str) -> Result<String> {
    let text = path.to_string_lossy().to_string();
    if text.is_empty() || text.contains('\n') || text.contains('\t') || text.contains('\r') {
        return fail(format!("{label} contains an unsupported character"));
    }
    Ok(text)
}

/* ----------------------------------------------------------------- manifest */

struct InstallFile {
    logical: PathBuf,
    mode: u32,
    size: u64,
    hash: u64,
}

struct Manifest {
    prefix: PathBuf,
    bindir: PathBuf,
    libdir: PathBuf,
    includedir: PathBuf,
    sharedir: PathBuf,
    files: Vec<InstallFile>,
    dirs: Vec<PathBuf>,
}

fn fnv_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn fnv_file(path: &Path) -> io::Result<(u64, u64)> {
    let mut file = File::open(path)?;
    let mut buf = [0u8; 64 * 1024];
    let mut size = 0u64;
    let mut hash = 0xcbf29ce484222325u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hash = fnv_update(hash, &buf[..n]);
    }
    Ok((size, hash))
}

fn manifest_text(layout: &Layout, files: &[InstallFile], dirs: &BTreeSet<PathBuf>) -> Result<String> {
    let mut text = String::new();
    text.push_str(MAGIC);
    text.push('\n');
    text.push_str(&format!("version\t{VERSION}\n"));
    text.push_str(&format!(
        "prefix\t{}\n",
        logical_string(&layout.prefix, "prefix")?
    ));
    text.push_str(&format!(
        "bindir\t{}\n",
        logical_string(&layout.bindir, "bindir")?
    ));
    text.push_str(&format!(
        "libdir\t{}\n",
        logical_string(&layout.libdir, "libdir")?
    ));
    text.push_str(&format!(
        "includedir\t{}\n",
        logical_string(&layout.includedir, "includedir")?
    ));
    text.push_str(&format!(
        "sharedir\t{}\n",
        logical_string(&layout.sharedir, "sharedir")?
    ));
    for dir in dirs {
        text.push_str(&format!("dir\t{}\n", logical_string(dir, "directory")?));
    }
    for file in files {
        text.push_str(&format!(
            "file\t{}\t{:04o}\t{}\t{:016x}\n",
            logical_string(&file.logical, "file")?,
            file.mode,
            file.size,
            file.hash
        ));
    }
    Ok(text)
}

fn parse_manifest(text: &str) -> Result<Manifest> {
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return fail("unsupported or corrupt install manifest");
    }

    let mut prefix = None;
    let mut bindir = None;
    let mut libdir = None;
    let mut includedir = None;
    let mut sharedir = None;
    let mut files = Vec::new();
    let mut dirs = Vec::new();

    for line in lines {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let Some(kind) = parts.next() else {
            return fail("corrupt manifest line");
        };
        match kind {
            "version" => {
                if parts.next().is_none() {
                    return fail("corrupt manifest version");
                }
            }
            "prefix" | "bindir" | "libdir" | "includedir" | "sharedir" => {
                let Some(value) = parts.next() else {
                    return fail("corrupt manifest path");
                };
                let path = absolute(Path::new(value), kind)?;
                match kind {
                    "prefix" => prefix = Some(path),
                    "bindir" => bindir = Some(path),
                    "libdir" => libdir = Some(path),
                    "includedir" => includedir = Some(path),
                    "sharedir" => sharedir = Some(path),
                    _ => unreachable!(),
                }
            }
            "dir" => {
                let Some(value) = parts.next() else {
                    return fail("corrupt manifest directory");
                };
                dirs.push(absolute(Path::new(value), "directory")?);
            }
            "file" => {
                let (Some(path), Some(mode), Some(size), Some(hash)) =
                    (parts.next(), parts.next(), parts.next(), parts.next())
                else {
                    return fail("corrupt manifest file entry");
                };
                let mode = u32::from_str_radix(mode, 8)
                    .map_err(|_| "invalid file mode in manifest".to_string())?;
                let size = size
                    .parse::<u64>()
                    .map_err(|_| "invalid file size in manifest".to_string())?;
                let hash = u64::from_str_radix(hash, 16)
                    .map_err(|_| "invalid file hash in manifest".to_string())?;
                files.push(InstallFile {
                    logical: absolute(Path::new(path), "file")?,
                    mode,
                    size,
                    hash,
                });
            }
            _ => return fail(format!("unknown manifest entry: {kind}")),
        }
    }

    Ok(Manifest {
        prefix: prefix.ok_or_else(|| "manifest has no prefix".to_string())?,
        bindir: bindir.ok_or_else(|| "manifest has no bindir".to_string())?,
        libdir: libdir.ok_or_else(|| "manifest has no libdir".to_string())?,
        includedir: includedir.ok_or_else(|| "manifest has no includedir".to_string())?,
        sharedir: sharedir.ok_or_else(|| "manifest has no sharedir".to_string())?,
        files,
        dirs,
    })
}

fn read_manifest(path: &Path) -> Result<Manifest> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read manifest {}: {e}", path.display()))?;
    parse_manifest(&text)
}

fn validate_manifest_entry(path: &Path, roots: &[PathBuf]) -> Result<()> {
    if path == Path::new("/") {
        return fail("refusing to manage the filesystem root");
    }
    if is_user_data(path) {
        return fail(format!("manifest points at user data: {}", path.display()));
    }
    if !roots
        .iter()
        .any(|root| root != Path::new("/") && (path == root || path.starts_with(root)))
    {
        return fail(format!(
            "manifest path is outside the managed prefix: {}",
            path.display()
        ));
    }
    Ok(())
}

/* --------------------------------------------------------------- filesystem */

fn temp_path(dest: &Path) -> Result<PathBuf> {
    let parent = dest
        .parent()
        .ok_or_else(|| format!("destination has no parent: {}", dest.display()))?;
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("destination has no file name: {}", dest.display()))?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    Ok(parent.join(format!(
        ".{name}.xenus-tmp-{}-{seq}",
        process::id()
    )))
}

fn copy_atomic(source: &Path, destination: &Path, mode: u32) -> Result<InstallFile> {
    let parent = destination
        .parent()
        .ok_or_else(|| format!("destination has no parent: {}", destination.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    if destination.is_dir() {
        return fail(format!(
            "destination is a directory: {}",
            destination.display()
        ));
    }

    let temp = temp_path(destination)?;
    let _ = fs::remove_file(&temp);
    let mut input = File::open(source)
        .map_err(|e| format!("cannot read {}: {e}", source.display()))?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| format!("cannot create {}: {e}", temp.display()))?;

    let mut buf = [0u8; 64 * 1024];
    let mut size = 0u64;
    let mut hash = 0xcbf29ce484222325u64;
    let copy_result = (|| -> io::Result<()> {
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            output.write_all(&buf[..n])?;
            size += n as u64;
            hash = fnv_update(hash, &buf[..n]);
        }
        output.sync_all()
    })();

    if let Err(e) = copy_result {
        drop(output);
        let _ = fs::remove_file(&temp);
        return fail(format!("cannot copy {}: {e}", source.display()));
    }
    drop(output);

    if let Err(e) = fs::set_permissions(&temp, fs::Permissions::from_mode(mode)) {
        let _ = fs::remove_file(&temp);
        return fail(format!("cannot set mode on {}: {e}", destination.display()));
    }
    if let Err(e) = fs::rename(&temp, destination) {
        let _ = fs::remove_file(&temp);
        return fail(format!(
            "cannot install {} -> {}: {e}",
            source.display(),
            destination.display()
        ));
    }

    Ok(InstallFile {
        logical: destination.to_path_buf(),
        mode,
        size,
        hash,
    })
}

fn write_manifest_atomic(path: &Path, text: &str) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("manifest has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    let temp = temp_path(path)?;
    let _ = fs::remove_file(&temp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| format!("cannot create {}: {e}", temp.display()))?;
    if let Err(e) = file.write_all(text.as_bytes()).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return fail(format!("cannot write manifest: {e}"));
    }
    drop(file);
    if let Err(e) = fs::set_permissions(&temp, fs::Permissions::from_mode(0o644)) {
        let _ = fs::remove_file(&temp);
        return fail(format!("cannot set manifest mode: {e}"));
    }
    fs::rename(&temp, path)
        .map_err(|e| format!("cannot install manifest {}: {e}", path.display()))
}

/* ----------------------------------------------------------------- install */

struct Item {
    source: PathBuf,
    logical: PathBuf,
    mode: u32,
    required: bool,
}

fn push_item(items: &mut Vec<Item>, source: PathBuf, logical: PathBuf, mode: u32, required: bool) {
    items.push(Item {
        source,
        logical,
        mode,
        required,
    });
}

fn build_items(opts: &Options, layout: &Layout) -> Result<Vec<Item>> {
    let source = &opts.source;
    if !source.is_dir() {
        return fail(format!("source tree not found: {}", source.display()));
    }

    let mut items = Vec::new();
    let binaries = [
        ("xenus", true),
        ("xenus-bios", false),
        ("xfirm", false),
        ("xrecovery", false),
    ];
    for (name, required) in binaries {
        push_item(
            &mut items,
            source.join(name),
            layout.bindir.join(name),
            0o755,
            required,
        );
    }

    let self_exe = env::current_exe()
        .map_err(|e| format!("cannot locate xenus-installer: {e}"))?;
    push_item(
        &mut items,
        self_exe,
        layout.bindir.join("xenus-installer"),
        0o755,
        true,
    );

    let sample = source.join("config/xenus-config.sample");
    push_item(
        &mut items,
        sample,
        layout.sharedir.join("config.sample"),
        0o644,
        true,
    );

    /* Desktop integration: a POSIX X session entry and a manual page.  Both
     * live at conventional locations derived from PREFIX, so display
     * managers and `man` discover XENUS without extra configuration. */
    push_item(
        &mut items,
        source.join("packaging/xenus-session"),
        layout.bindir.join("xenus-session"),
        0o755,
        true,
    );
    push_item(
        &mut items,
        source.join("packaging/xenus.desktop"),
        layout.prefix.join("share/xsessions/xenus.desktop"),
        0o644,
        true,
    );
    push_item(
        &mut items,
        source.join("docs/xenus.1"),
        layout.prefix.join("share/man/man1/xenus.1"),
        0o644,
        false,
    );

    for doc in README_DOCS {
        let name = Path::new(doc)
            .file_name()
            .map(|n| n.to_os_string())
            .ok_or_else(|| format!("invalid documentation path: {doc}"))?;
        push_item(
            &mut items,
            source.join(doc),
            layout.sharedir.join("docs").join(name),
            0o644,
            false,
        );
    }

    if opts.with_dev {
        let include_dir = source.join("include/xenus");
        let entries = fs::read_dir(&include_dir)
            .map_err(|e| format!("cannot read {}: {e}", include_dir.display()))?;
        let mut headers = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot read header entry: {e}"))?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("h") {
                headers.push(path);
            }
        }
        headers.sort();
        for header in headers {
            let name = header
                .file_name()
                .map(|n| n.to_os_string())
                .ok_or_else(|| "invalid header name".to_string())?;
            push_item(
                &mut items,
                header,
                layout.includedir.join("xenus").join(name),
                0o644,
                true,
            );
        }
        push_item(
            &mut items,
            opts.app_lib.clone(),
            layout.libdir.join("libxenusapp.a"),
            0o644,
            true,
        );
        push_item(
            &mut items,
            opts.ucore_lib.clone(),
            layout.libdir.join("libxenusucore.a"),
            0o644,
            true,
        );
    }

    Ok(items)
}

fn print_item(logical: &Path, mode: u32) {
    println!("  {} ({:04o})", logical.display(), mode);
}

fn cmd_install(opts: &Options) -> Result<()> {
    let layout = Layout::from_options(opts)?;
    let items = build_items(opts, &layout)?;
    let mut dirs = BTreeSet::new();

    if opts.dry_run {
        println!("Would install XENUS under {}", layout.prefix.display());
        for item in &items {
            if item.source.exists() || item.required {
                print_item(&item.logical, item.mode);
                if let Some(parent) = item.logical.parent() {
                    dirs.insert(parent.to_path_buf());
                }
            }
        }
        println!("  {} (0644)", layout.manifest_logical().display());
        return Ok(());
    }

    let mut installed = Vec::new();
    for item in &items {
        if !item.source.exists() {
            if item.required {
                return fail(format!(
                    "required install file is missing: {}",
                    item.source.display()
                ));
            }
            eprintln!(
                "warning: optional file not found, skipping: {}",
                item.source.display()
            );
            continue;
        }
        let destination = layout.resolve(&item.logical);
        checked_destination(&destination)?;
        let record = copy_atomic(&item.source, &destination, item.mode)?;
        if let Some(parent) = item.logical.parent() {
            dirs.insert(parent.to_path_buf());
        }
        installed.push(InstallFile {
            logical: item.logical.clone(),
            mode: record.mode,
            size: record.size,
            hash: record.hash,
        });
    }

    dirs.insert(layout.sharedir.clone());
    let manifest_path = layout.resolve(&layout.manifest_logical());
    checked_destination(&manifest_path)?;
    let text = manifest_text(&layout, &installed, &dirs)?;
    write_manifest_atomic(&manifest_path, &text)?;

    println!(
        "Installed XENUS {VERSION}: {} files under {}",
        installed.len(),
        layout.prefix.display()
    );
    for file in &installed {
        print_item(&file.logical, file.mode);
    }
    println!("  {} (0644)", layout.manifest_logical().display());

    if layout.destdir.as_os_str().is_empty() {
        let in_path = env::var_os("PATH")
            .map(|path| env::split_paths(&path).any(|dir| dir == layout.bindir))
            .unwrap_or(false);
        if !in_path {
            eprintln!(
                "warning: {} is not in PATH; add it or use --prefix /usr",
                layout.bindir.display()
            );
        }
        println!("\nRun the desktop with: xenus");
    } else {
        println!("\nStaged install in {}", layout.destdir.display());
    }
    Ok(())
}

/* --------------------------------------------------------------- uninstall */

fn cmd_uninstall(opts: &Options) -> Result<()> {
    let layout = Layout::from_options(opts)?;
    let manifest_path = layout.resolve(&layout.manifest_logical());
    if !manifest_path.exists() {
        return fail(format!(
            "no XENUS install manifest at {}; nothing removed",
            manifest_path.display()
        ));
    }
    let manifest = read_manifest(&manifest_path)?;
    if manifest.prefix != layout.prefix
        || manifest.bindir != layout.bindir
        || manifest.libdir != layout.libdir
        || manifest.includedir != layout.includedir
        || manifest.sharedir != layout.sharedir
    {
        return fail(
            "manifest layout does not match --prefix/--bindir/--libdir/--includedir/--sharedir",
        );
    }
    let roots = layout.roots();

    println!(
        "{} XENUS from {}",
        if opts.dry_run {
            "Would uninstall"
        } else {
            "Uninstalling"
        },
        manifest.prefix.display()
    );

    let mut removed = 0usize;
    let mut kept = 0usize;
    for file in &manifest.files {
        validate_manifest_entry(&file.logical, &roots)?;
        let destination = layout.resolve(&file.logical);
        checked_destination(&destination)?;

        let metadata = match fs::symlink_metadata(&destination) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return fail(format!("cannot inspect {}: {e}", destination.display())),
        };

        let mut owned = metadata.file_type().is_file();
        if owned {
            match fnv_file(&destination) {
                Ok((size, hash)) => {
                    owned = size == file.size && hash == file.hash;
                }
                Err(_) => owned = false,
            }
        }

        if !owned && !opts.force {
            eprintln!(
                "warning: keeping modified file (use --force to remove): {}",
                file.logical.display()
            );
            kept += 1;
            continue;
        }

        if opts.dry_run {
            println!("  would remove {}", file.logical.display());
            removed += 1;
            continue;
        }
        match fs::remove_file(&destination) {
            Ok(()) => {
                println!("  removed {}", file.logical.display());
                removed += 1;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return fail(format!("cannot remove {}: {e}", destination.display())),
        }
    }

    if !opts.dry_run {
        if kept == 0 || opts.force {
            match fs::remove_file(&manifest_path) {
                Ok(()) => println!("  removed {}", layout.manifest_logical().display()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return fail(format!("cannot remove manifest: {e}")),
            }
        } else {
            println!(
                "  kept {} so --force can finish the uninstall",
                layout.manifest_logical().display()
            );
        }
    } else {
        println!("  would remove {}", layout.manifest_logical().display());
    }

    let mut dirs = manifest.dirs.clone();
    dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    for dir in dirs {
        validate_manifest_entry(&dir, &roots)?;
        let destination = layout.resolve(&dir);
        checked_destination(&destination)?;
        if opts.dry_run {
            println!("  would remove directory if empty {}", dir.display());
            continue;
        }
        match fs::remove_dir(&destination) {
            Ok(()) => println!("  removed empty directory {}", dir.display()),
            Err(e) if e.kind() == io::ErrorKind::NotFound
                || e.raw_os_error() == Some(39)
                || e.raw_os_error() == Some(17) => {}
            Err(e) => return fail(format!("cannot remove {}: {e}", destination.display())),
        }
    }

    println!(
        "Done: {removed} removed, {kept} modified file(s) kept. User configuration was not touched."
    );
    if kept > 0 && !opts.force {
        println!("Re-run with --force to remove the kept files.");
    }
    Ok(())
}

fn load_manifest_for_layout(layout: &Layout) -> Result<Manifest> {
    let manifest_path = layout.resolve(&layout.manifest_logical());
    if !manifest_path.exists() {
        return fail(format!(
            "no XENUS install manifest at {}; nothing to check",
            manifest_path.display()
        ));
    }
    let manifest = read_manifest(&manifest_path)?;
    if manifest.prefix != layout.prefix
        || manifest.bindir != layout.bindir
        || manifest.libdir != layout.libdir
        || manifest.includedir != layout.includedir
        || manifest.sharedir != layout.sharedir
    {
        return fail(
            "manifest layout does not match --prefix/--bindir/--libdir/--includedir/--sharedir",
        );
    }
    Ok(manifest)
}

fn cmd_verify(opts: &Options) -> Result<()> {
    let layout = Layout::from_options(opts)?;
    let manifest = load_manifest_for_layout(&layout)?;
    let roots = layout.roots();
    let mut issues = 0usize;

    println!("Verifying XENUS under {}", manifest.prefix.display());
    for file in &manifest.files {
        validate_manifest_entry(&file.logical, &roots)?;
        let destination = layout.resolve(&file.logical);
        let meta = match fs::symlink_metadata(&destination) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                println!("  missing  {}", file.logical.display());
                issues += 1;
                continue;
            }
            Err(e) => {
                return fail(format!(
                    "cannot inspect {}: {e}",
                    destination.display()
                ))
            }
        };
        if !meta.file_type().is_file() {
            println!("  not a regular file  {}", file.logical.display());
            issues += 1;
            continue;
        }
        let mode = meta.permissions().mode() & 0o777;
        if mode != file.mode {
            println!(
                "  wrong mode {:04o} (expected {:04o})  {}",
                mode,
                file.mode,
                file.logical.display()
            );
            issues += 1;
        }
        match fnv_file(&destination) {
            Ok((size, hash)) => {
                if size != file.size || hash != file.hash {
                    println!("  modified  {}", file.logical.display());
                    issues += 1;
                }
            }
            Err(e) => {
                println!("  unreadable  {} ({e})", file.logical.display());
                issues += 1;
            }
        }
    }

    if issues > 0 {
        println!(
            "Verification found {issues} issue(s). Run `xenus-installer repair` to restore owned files."
        );
        return fail("verification failed");
    }
    println!(
        "Verified {} file(s); all recorded content is intact.",
        manifest.files.len()
    );
    Ok(())
}

fn cmd_repair(opts: &Options) -> Result<()> {
    let layout = Layout::from_options(opts)?;
    let manifest = load_manifest_for_layout(&layout)?;

    println!(
        "Repairing {} recorded file(s) under {}",
        manifest.files.len(),
        manifest.prefix.display()
    );
    if opts.dry_run {
        let items = build_items(opts, &layout)?;
        for item in &items {
            if item.source.exists() || item.required {
                print_item(&item.logical, item.mode);
            }
        }
        return Ok(());
    }
    cmd_install(opts)
}

fn cmd_status(opts: &Options) -> Result<()> {
    let layout = Layout::from_options(opts)?;
    let manifest_path = layout.resolve(&layout.manifest_logical());
    if !manifest_path.exists() {
        println!("XENUS is not installed under {}", layout.prefix.display());
        return fail("no install manifest");
    }
    let manifest = read_manifest(&manifest_path)?;
    println!("XENUS installed under {}", manifest.prefix.display());
    println!("  bindir:     {}", manifest.bindir.display());
    println!("  libdir:     {}", manifest.libdir.display());
    println!("  includedir: {}", manifest.includedir.display());
    println!("  sharedir:   {}", manifest.sharedir.display());
    for file in &manifest.files {
        println!("  file {} ({:04o})", file.logical.display(), file.mode);
    }
    Ok(())
}

/* -------------------------------------------------------------------- main */

fn run() -> Result<()> {
    let Some(opts) = parse_args()? else {
        return Ok(());
    };
    if opts.command == "install" {
        opts.source
            .canonicalize()
            .map(|_| ())
            .map_err(|e| format!("source tree not found: {}: {e}", opts.source.display()))?;
    }
    match opts.command.as_str() {
        "install" => cmd_install(&opts),
        "uninstall" => cmd_uninstall(&opts),
        "status" => cmd_status(&opts),
        "verify" => cmd_verify(&opts),
        "repair" => cmd_repair(&opts),
        other => fail(format!("unknown command: {other}")),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("xenus-installer: {e}");
        process::exit(1);
    }
}
