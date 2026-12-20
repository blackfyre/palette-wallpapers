# Security and threat boundary

This document states what the background service defends against and what it does not (OpenSpec change `add-background-service`, spec `session-ownership`; handover §5).

## What the service treats as hostile

- **Imported files and folders.** Manifests, image bytes and the submitted paths are hostile input. Import opens the source through descriptor-relative, no-follow handles, refuses symlinks and special files at every level, copies the referenced regular files into a private staging directory, closes the source handles and validates only the staged copy. A source that changes after it was copied has no effect.
- **Managed files at rest.** Posters, previews and Apply validate the managed copy again before use. A copy that no longer validates reports `invalid` or `missing` and is not applied.
- **Responses and logs.** The contract server normalises and checks every response before it leaves the process. Log lines carry event names, contract codes and counts only, never paths, hardware serials or manifest text.

## The same-UID limitation

The service runs as the logged-in user, on that user's session bus. **Any process running as the same user can call every method**, read and change the managed library and state files, and edit the cosmic-bg configuration directly. The service does not and cannot defend against a hostile process with the user's own identity: the D-Bus session bus gives no stronger caller identity, and the files are the user's own. This matches every other per-user desktop service.

## The writer lock is cooperative

Two logins of the same user share one library. The first service instance to start takes an exclusive `flock` on `writer.lock` in the runtime directory (`$XDG_RUNTIME_DIR/palette-wallpapers/`); any other instance runs read-only and answers mutations and imports with `Busy`. **The lock is cooperative**: it coordinates well-behaved instances of this service and protects against accidental concurrent writes. It is not a security boundary, because any same-user process can ignore it or remove the file.

## Privileges

- The service refuses to start with effective UID 0.
- The systemd user unit sets `NoNewPrivileges=yes`, restricts sockets to `AF_UNIX` and denies IP traffic. The service opens no network listener and makes no network traffic.
- Data directories are created with mode 0700 and files with mode 0600.

## Native background configuration

Until G1 passes, still wallpapers are shown by writing the stock cosmic-bg configuration through cosmic-config (issue #34). The service never starts, stops, replaces or signals cosmic-bg or any session process. It writes the configurations of both theme modes. Before its first write to a configuration key it records the previous content and file mode durably in `native-snapshot.json`, apart from the state, and "restore native" or `scripts/uninstall.sh` puts them back. It refuses to write a key that is a symbolic link. A key that native settings changed after the service's last write is left as the user set it.
