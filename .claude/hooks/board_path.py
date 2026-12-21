"""Where this session's board lives: one board per Claude session.

Every hook input carries the session id; subagents report under their parent's
session, so a session and its agents share one board and parallel sessions never do.
"""
import os


def project_dir(payload: dict) -> str:
    """The worktree root when the session works in a worktree, else the project root."""
    cwd = payload.get("cwd") or ""
    marker = os.sep + os.path.join(".claude", "worktrees") + os.sep
    if marker in cwd:
        root, rest = cwd.split(marker, 1)
        return os.path.join(root, ".claude", "worktrees", rest.split(os.sep, 1)[0])
    return os.environ.get("CLAUDE_PROJECT_DIR") or cwd or os.getcwd()


def board_file(payload: dict) -> str:
    project = project_dir(payload)
    session = (payload.get("session_id") or "").strip()
    if not session:
        # Never guess a shared file: a board another session reads is worse than none.
        raise ValueError("hook input has no session_id")
    return os.path.join(project, ".claude", "board", "sessions", session + ".md")
