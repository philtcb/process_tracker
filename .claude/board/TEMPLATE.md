# Board: <feature name>

Round: 1 · Status: planning
Closes: <B# from BACKLOG.md, or "new">

## CHECKPOINT

<Planner writes this, max 50 words, at the end of every round. It is the ONLY
history any agent reads. Round 1 leaves it empty.>

<!--
  The brief for coder, tester and reviewer. Planner owns everything above the
  ENTRIES line.

  WHAT to build — never WHY it was decided. No dates, no owner rulings, no
  DECISIONS.md citations, no history of rejected approaches, no Planner
  corrections. That record belongs in DECISIONS.md, not here. An agent that
  knows the decision is an agent that argues with it.

  Agents never read below the ENTRIES line. The hook appends there; it is
  Planner's log, not context.
-->

## GOALS

Max 3. Each names a user-visible outcome. Set once, never edited, never added to.

1.
2.
3.

## DO NOT

Bare imperatives, no reasoning. If you think one of these is wrong, stop and
return to Planner — do not act on the disagreement.

-

## BUILD

- **Outcome:** <what the user experiences when this works>
- **Behaviour:** <numbered steps, enough to implement from cold>
- **Reuse:** <path — an existing implementation to build on, or "none found">
- **Do not rebuild:** <what already works and must be left alone>
- **Out of scope:** <what to leave untouched>

---

# ENTRIES

Planner's log. The hook appends here. **Agents do not read this section.**
