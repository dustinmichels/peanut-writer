# Writing with AI agents

A Peanut Writer document is [plain text and standard files](./peanut-format), so an AI agent can work on it directly:
no plugin, no export, no copy and paste. Point Claude Code, Codex, Cursor, Gemini CLI or any other coding agent at
the document's folder and ask it to draft a section, tighten the abstract, add and cite a reference, or chart your data
into `images/`. Keep the document open in Peanut Writer and its edits show up within a second. If you also have
unsaved changes, Peanut Writer asks which version to keep.

The agent writes the same files you do: Markdown in `Name.md`, references in `Name.bib`, pictures in `images/`. Your
template, settings and backups are untouched, and every change is plain text you can read and undo.

## The Peanut skill

An agent knows Markdown, but not Peanut Writer's extras: how to caption and number a figure, write a cross-reference,
lay out a picture grid, or cite from `Name.bib`. The **peanut-document** skill teaches it. A skill is a short
instruction file (`SKILL.md`) in the open [Agent Skills](https://agentskills.io) format, which most coding agents load
on their own when a task matches. This one tells the agent how a `.peanut` package is laid out, what goes in the front
matter, and the syntax for figures, tables, equations, references and citations.

It lives in the Peanut Writer repository at
[`skills/peanut-document`](https://github.com/dustinmichels/peanut-writer/tree/main/skills/peanut-document).

## Installing the skill

### Any agent, with one command

The [`skills`](https://github.com/vercel-labs/skills) installer (needs [Node.js](https://nodejs.org)) finds the coding
agents on your computer and puts the skill where each one looks:

```sh
npx skills add dustinmichels/peanut-writer --skill peanut-document -g
```

`-g` installs it for every project; leave it out to install it only in the current folder. Add `-a` to pick agents
yourself, for example `-a claude-code -a codex`. `npx skills update` fetches newer versions later.

### By hand

Copy the `skills/peanut-document` folder (keeping its name) into your agent's skills folder:

| Agent          | For every project            | For one project      |
| -------------- | ---------------------------- | -------------------- |
| Claude Code    | `~/.claude/skills/`          | `.claude/skills/`    |
| Codex          | `~/.agents/skills/`          | `.agents/skills/`    |
| Cursor         | `~/.cursor/skills/`          | `.agents/skills/`    |
| Gemini CLI     | `~/.gemini/skills/`          | `.agents/skills/`    |
| GitHub Copilot | `~/.copilot/skills/`         | `.agents/skills/`    |
| OpenCode       | `~/.config/opencode/skills/` | `.agents/skills/`    |

For example, for Claude Code:

```sh
git clone https://github.com/dustinmichels/peanut-writer
mkdir -p ~/.claude/skills
cp -R peanut-writer/skills/peanut-document ~/.claude/skills/
```

Other agents: check where yours looks for skills; the folder is the same everywhere. An agent without skill support
can still use it: paste `SKILL.md` into the chat, or ask the agent to read it first.

## Tips

- **Start the agent in the folder holding your document** (or in the `.peanut` package itself), so it can find it.
- **Name the document** in your request: "In `Thesis.peanut`, add a methods section…".
- **Save in Peanut Writer before asking for changes**, so the agent works on your latest text.
- **Use git** if you'd like a record of what the agent changed. Add `peanOUT/` and `backups/` to `.gitignore`.
