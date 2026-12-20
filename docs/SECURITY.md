# XENUS Security Center

The Security Center is the single security authority of XENUS. It replaces the
old scanner, policy, bait/mirage and duplicate logging/accounting modules with
one persistent store, one audit ring and one set of enforcement gates.

## Components

| Layer | File | Responsibility |
|---|---|---|
| Core gates/status | `src/security/core.c` | lifecycle, protection status, exec gate, plugin gate |
| Persistent store | `src/security/store.c` | app registry, trust, capability subjects, policy |
| Capability checks | `src/security/capability.c` | default-deny capability tests and labels |
| Audit ring | `src/security/audit.c` | 128-entry ring + per-event counters, metadata only |
| Sandbox/probes | `src/security/sandbox.c` | runtime detection and verified launch restrictions |
| Resource limits | `src/security/resource.c` | `rlimit` ceilings applied in sandboxed children |
| GUI | `src/security_gui.c` | status, mechanisms, apps/permissions, policy, audit, lock |

The store lives at `$XENUS_SECURITY_DIR`, else
`$XDG_CONFIG_HOME/xenus/security`, else `$HOME/.config/xenus/security`, in
`security.conf` (mode `0600`, directory `0700`, atomic replacement). It contains
only metadata: rules, trust states and capability masks.

## Trust and capabilities

Executables are registered on launch and start as **Unknown** with
`fs.read + fs.exec`. Trust is one of Unknown, Trusted, Untrusted or Blocked.
Blocked targets are denied; trusted targets are allowed; unknown system
binaries (root-owned, non-writable by group/other, under standard system
prefixes) are allowed; other unknown/untrusted targets are restricted or
sandboxed when a verified mechanism exists, otherwise denied.

Capabilities are per-subject bit masks (`fs.read`, `fs.write`, `fs.exec`,
`fs.watch`, `net`, `device`, `spawn`, `config`, `audit`, `plugin.load`).
Unknown subjects hold nothing. Capability checks in the shared process are
**policy-level mediation**; they do not become kernel enforcement. Native
plugins load in-process only when their resolved path is explicitly Trusted
and carry only the plugin default set (`fs.read + config + audit`). Plugins
are rejected if they are symlinks or non-regular files.

Shell metacharacters in a launch command are refused by the exec gate. Direct
exec goes through the same gate for `spawn()` and the graphical run dialog.

## Linux and mobile mechanism detection

Every mechanism is probed at runtime with a real operation; no value is
inferred from a kernel version or a header:

- `no_new_privs` and `rlimit` via a forked probe;
- seccomp BPF via an installed filter that must deny `getppid()` with `EPERM`;
- mount-namespace filesystem hiding via a user+mount namespace probe (disabled
  under PRoot, where unshare is emulated and mounts would leak);
- AppArmor via `/sys/module/apparmor/parameters/enabled` and confinement of
  the current process in `/proc/self/attr/current`;
- filesystem permissions via a real `0600` file ownership/mode check;
- UID/GID separation via `getresuid`/`getresgid`;
- Android/Termux and PRoot are detected from environment and `/proc/self/status`.

Unsupported mechanisms are reported as `UNAVAILABLE` or `LIMITED`, never as
active. **RESTRICT** applies `no_new_privs`, resource ceilings (including the
3 GiB `RLIMIT_DATA` cap) and a defensive seccomp filter when available.
**FULL** additionally requires verified seccomp, denies non-UNIX sockets and
process creation, and hides sensitive paths with a mount namespace when the
filesystem probe passed. If a tier cannot be applied, the child exits before
`exec` and the failure is audited.

## Limitations

- Sandboxed applications still run as the same user unless the host provides
  real UID/GID separation. AppArmor confinement is only reported when the
  current process is actually confined; XENUS does not install AppArmor
  profiles.
- In-process capability checks can be bypassed by native code making direct
  syscalls; only sandboxed launches receive kernel containment.
- Core X11 has no per-client isolation while applications are running.
- PRoot has no real mount/user namespaces, systemd, cgroups or udev, so those
  kernel features are reported unavailable and fail closed.
- Under Android/Termux, host kernel controls depend on the Termux/PRoot kernel
  and seccomp policy; detection drives whether tiers are offered.

## Audit

The audit ring stores timestamp, event id, risk, subject and short detail. It
never stores file contents or passwords. Actions (trust/permission/policy
changes, blocked process/plugin/capability checks, sandbox outcomes and
unavailable features) are mirrored to the session log at info/warn level.
