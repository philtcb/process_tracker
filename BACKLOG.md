# process_tracker — Backlog

**Open work only.** The recorder appends; it never deletes. When a verified completion closes an
item, the recorder reports it as **closeable** and a human deletes the entry — git carries the
history of what was done. For *why* things are the way they are, read `DECISIONS.md`. For where
the project stands now, read `STATE.md`.

**Admission rule:** an item is admitted if it names a **user-visible outcome**, OR if it is a
**concrete code change that unblocks a named user-visible item, citing that item's ID**. Anything
else is not a backlog item.

> Failure cases parked during design are listed in `docs/DESIGN.md`, section 13. They become
> backlog items once code exists and they are observed.

---

## Open

### B? · `sudo` jobs show their real command under plain `tw ls`
Under plain `tw ls`, `sudo npm install` shows as `sudo node · web-app`, and `sudo bash build.sh` is not listed at all (it cannot be told apart from `sudo -s`). Outcome wanted: both show as `npm install · web-app` / `build.sh · <project>` without the user typing `sudo tw ls`. macOS lets only root read a `sudo` process's arguments (xnu `bsd/kern/kern_sysctl.c` sysctl_procargsx effective-UID check), so this needs a root helper or the optional shell hook (`docs/DESIGN.md` section 4.6).
