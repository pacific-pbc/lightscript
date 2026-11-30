---
n: 32
kind: new
fix: none
pr: lsc/lane1-skill
---

# A `lightscript` skill for coding agents, copied at each bump

1. What changed. `.claude/skills/lightscript/SKILL.md` lists the
   language's reserved words (keywords, capabilities and core type
   names) and its core rules, with one example that runs. Claude Code
   lists the skill, with its description that holds the reserved words,
   to agents in a project that has the file, and loads the rest when the
   work is LightScript. Tests keep its lists
   equal to the compiler's. docs/lightscript.md has the same keywords
   under "Names and reserved words".
2. What they see. The tool that bumps consumers' lsc pins writes the commit's copy of
   the file into the consumer and reports
   `1. the lightscript skill, copied from <commit>: .claude/skills/lightscript/SKILL.md`.
   The first bump adds it as a new file, so `git status` shows it where
   `git diff` does not. A later bump replaces it with the new commit's
   copy, and edits made in the consumer are lost.
3. Who it hits. Every consumer, at its next bump. No source changes.
4. What to do. Commit the file with the bump. Don't edit it in the
   consumer: change it in lightscript.
