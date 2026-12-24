// The only file an agent edits. See RULES.md.
window.SESSION = {
  "focus": {
    "title": "On your Mac, tw shows the long-running jobs in your terminals: what each is, how long it has run, and whether it is doing anything",
    "doneWhen": [
      "tw ls and tw top list your terminal jobs with readable titles, and leave out editors, pagers, shells and other interactive programs, on your Mac",
      "tw top shows working, quiet or paused for each job and uses under 1% CPU on your Mac",
      "tw top shows each job's child steps under it (e.g. brew upgrade running curl, then tar)"
    ],
    "confirmed": false,
    "changes": []
  },
  "turns": [
    {
      "n": 1,
      "topic": "tw-mac",
      "tldr": "Work so far, recorded after the fact: tw ls, tw top and liveness are merged on main; the CPU fix and script titles are in PR #7; child steps are next.",
      "done": [
        "tw ls built and merged to main (PR #5)",
        "tw top built and merged (PR #4, then #5)",
        "Liveness (working / quiet / paused) built and merged (PR #6)",
        "CPU fix and script subcommand titles built; PR #7 open, not merged",
        "Mac test checklist page made; owner ran most of it",
        "Repeat-check hook fix, plain-English guide docs/how-it-works.md, three explainers"
      ],
      "found": [
        { "text": "macOS lets only root read a sudo process's full command, so plain tw ls shows sudo npm install as sudo node", "basis": "verified", "evidence": "xnu kern_sysctl.c and proc_info.c effective-uid checks, read by the premise audit; owner's Mac showed sudo sleep under tw ls and sleep 60 under sudo tw ls" },
        { "text": "Linux tests and lint pass on every branch so far", "basis": "verified", "evidence": "cargo test --workspace and cargo clippy run in this session after each round" },
        { "text": "tw ls, tw top and liveness Mac tests passed on GitHub's Mac", "basis": "verified", "evidence": "CI logs read: runs 50978511805 (tw top, 4.47 ms per refresh) and 51075971389 (liveness tests, 5.69 ms)" },
        { "text": "Most GitHub Mac CI jobs never start: cancelled after 15 minutes with no runner", "basis": "verified", "evidence": "job annotations read: 'not acquired by Runner of type hosted'; 12 of 18 Mac jobs had 0 steps" },
        { "text": "On the owner's Mac, terminal-name lookups cost 13.2 of 17.8 ms per tw top refresh", "basis": "reported", "evidence": "owner's breakdown pasted into the checklist page; not run by me" },
        { "text": "After remembering terminal names, a refresh costs 4.43 ms on the owner's Mac and the full test suite passes", "basis": "reported", "evidence": "owner's pasted output and the owner's chat message" },
        { "text": "Most of the owner's hand-test checklist steps passed", "basis": "reported", "evidence": "pass, fail and unsure marks saved by the owner on the checklist page" },
        { "text": "brew upgrade shows as brew.rb upgrade on the PR #7 branch", "basis": "assumed", "evidence": "title test and the audit's probe with Homebrew's real command line; not seen in tw top on a Mac" }
      ],
      "decide": [
        { "text": "Find jobs by process group or by direct children of the shell", "choice": "process groups" },
        { "text": "How sudo jobs show without root", "choice": "sudo node under plain tw ls; npm install under sudo tw ls" },
        { "text": "Mac process-list layout: own copy or the libproc crate", "choice": "own copy with a size check" },
        { "text": "CPU fix approach", "choice": "measure first; then remember terminal names" },
        { "text": "Script titles", "choice": "keep up to two plain words after the script; no brew-specific rule" },
        { "text": "Approve the main focus and done-when checks above" }
      ],
      "caveats": [
        "Recorded after the fact from the conversation, not as it happened",
        "PR #7 is not merged yet",
        "Child steps (done-when check 3) not started",
        "Project records (STATE.md, DECISIONS.md, backlog numbers) not updated on main yet"
      ],
      "nodes": [
        { "id": "tw-mac", "label": "tw on your Mac", "from": null, "status": "on goal", "happened": "Owner asked for tw's first features, per docs/DESIGN.md." },
        { "id": "tw-ls", "label": "tw ls lists terminal jobs", "from": "tw-mac", "status": "done", "happened": "Two fix rounds: sudo, shebang REPLs, editors and pagers had leaked into the list.", "decided": "Merged in PR #5; owner's hand tests passed." },
        { "id": "job-model", "label": "Jobs by process group", "from": "tw-ls", "status": "done", "happened": "Owner asked why not children of the shell.", "decided": "Keep process groups." },
        { "id": "sudo-names", "label": "sudo job names without root", "from": "tw-ls", "status": "done", "happened": "Premise audit: macOS hides root processes' commands.", "decided": "Show sudo node; real name under sudo tw ls." },
        { "id": "tw-top", "label": "tw top live view", "from": "tw-mac", "status": "done", "happened": "Built with ratatui after the watch -n1 tw ls question.", "decided": "Merged (PR #4, then #5)." },
        { "id": "liveness", "label": "Working, quiet, paused", "from": "tw-top", "status": "done", "happened": "Mac tests fixed so they could fail.", "decided": "Merged in PR #6." },
        { "id": "cpu-fix", "label": "Under 1% CPU on your Mac", "from": "liveness", "status": "on goal", "happened": "Owner's Mac measured 17.8 ms per refresh; the breakdown blamed terminal-name lookups.", "decided": "Remember names; 4.43 ms; PR #7 open." },
        { "id": "script-titles", "label": "Script titles keep subcommand", "from": "tw-ls", "status": "on goal", "happened": "brew upgrade showed as brew.rb.", "decided": "brew.rb upgrade; in PR #7." },
        { "id": "mac-checklist", "label": "Mac test checklist page", "from": "tw-mac", "status": "done", "happened": "Owner asked for a page to tick steps and leave output." },
        { "id": "child-steps", "label": "Child steps under each job", "from": "tw-top", "status": "on goal", "happened": "Owner noticed brew upgrade's helpers aren't shown.", "decided": "Next board after PR #7." },
        { "id": "ci-runners", "label": "GitHub Mac runner shortage", "from": "tw-mac", "status": "parked", "happened": "Mac CI jobs cancelled without a runner; investigated and explained." },
        { "id": "hook-fix", "label": "Repeat-check hook fix", "from": "tw-mac", "status": "done", "happened": "Hook registered three times blocked commands that never ran; owner asked to fix it." },
        { "id": "guide-doc", "label": "docs/how-it-works.md guide", "from": "tw-mac", "status": "done", "happened": "Owner asked for a plain-English guide to the mechanisms." },
        { "id": "leftovers", "label": "Backlog leftovers", "from": "tw-mac", "status": "parked", "happened": "Seven non-blocking issues filed in BACKLOG.md, e.g. start-up flash, wide characters, tsx watch." }
      ]
    },
    {
      "n": 2,
      "topic": "cpu-fix",
      "tldr": "Checked PR #7 after GitHub's subscription notice: mergeable, no comments, CI still running.",
      "found": [
        { "text": "PR #7 can be merged cleanly, has no review comments, and its CI is in progress (Linux running, Mac queued)", "basis": "verified", "evidence": "GitHub API read of PR #7 and its check runs at head 31cfea4" }
      ]
    },
    // ADD NEW TURNS ABOVE THIS LINE (end every turn with a comma)
  ]
};
