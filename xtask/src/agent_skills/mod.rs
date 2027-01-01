//! Generates synchronized Codex and Claude skill files from canonical definitions.

use std::path::{Path, PathBuf};

const USAGE: &str = "\
usage: cargo xtask gen-agent-skills [--check]

  --check  Compare every generated skill file against what SKILLS currently
           renders and fail on any difference, without writing anything.
           The fast preflight profile runs this.

Writes, for every entry in SKILLS: .agents/skills/<name>/SKILL.md, its
agents/openai.yaml sidecar, and .claude/skills/<name>/SKILL.md. All three are
committed, generated output — edit the canonical body in this file, not the
generated files, and regenerate.";

const MARKER_MD: &str =
    "<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->";
const MARKER_YAML: &str =
    "# AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`.";

struct Skill {
    name: &'static str,
    description: &'static str,
    display_name: &'static str,
    short_description: &'static str,
    default_prompt: &'static str,
    claude_extra: &'static str,
    body: &'static str,
}

mod bodies_capture_finish;
mod bodies_choosing_dependencies;
mod bodies_fragment_pr_ready;
mod bodies_preflight_verify;

use bodies_capture_finish::*;
use bodies_choosing_dependencies::*;
use bodies_fragment_pr_ready::*;
use bodies_preflight_verify::*;

const SKILLS: &[Skill] = &[
    Skill {
        name: "capture-learning",
        description: "Use when a verified problem is likely to recur or a repeated task could become a script, hook, skill, or subagent.",
        display_name: "Capture Learning",
        short_description: "Turn recurring problems into lasting repo fixes",
        default_prompt: "Use $capture-learning to turn a recurring problem or repeated task into the smallest lasting repository fix.",
        claude_extra: "",
        body: BODY_CAPTURE_LEARNING,
    },
    Skill {
        name: "checkpoint",
        description: "Use when asked for a checkpoint or before interruption or a risky multi-step operation.",
        display_name: "Checkpoint Progress",
        short_description: "Commit resumable progress without broken state",
        default_prompt: "Use $checkpoint to save meaningful progress for a future session.",
        claude_extra: "disable-model-invocation: true\nallowed-tools:\n  - Bash\n",
        body: BODY_CHECKPOINT,
    },
    Skill {
        name: "choosing-dependencies",
        description: "Use before adding, upgrading or enabling a feature of a crate, package or tool, or on a Cargo.toml or Cargo.lock diff.",
        display_name: "Choosing Dependencies",
        short_description: "Decide in-house or library under the owner's rule",
        default_prompt: "Use $choosing-dependencies to decide, record and adopt or refuse a dependency under the owner's rule.",
        claude_extra: "",
        body: BODY_CHOOSING_DEPENDENCIES,
    },
    Skill {
        name: "ci-precheck",
        description: "Use before committing, pushing, or opening a PR for Rust changes, to run the local checks.",
        display_name: "CI Precheck",
        short_description: "Run the repository CI commands locally",
        default_prompt: "Use $ci-precheck to verify Rust changes before pushing.",
        claude_extra: "paths:\n  - core/**\n  - cli/**\n  - core-formats/**\n  - xtask/**\nallowed-tools:\n  - Bash\n",
        body: BODY_CI_PRECHECK,
    },
    Skill {
        name: "commit",
        description: "Use to commit task-owned changes through the repository pre-commit gate without disturbing unrelated work.",
        display_name: "Commit Safely",
        short_description: "Commit changes through the repository gate",
        default_prompt: "Use $commit to validate and commit the current repository changes safely.",
        claude_extra: "disable-model-invocation: true\nallowed-tools:\n  - Bash\n",
        body: BODY_COMMIT,
    },
    Skill {
        name: "finish",
        description: "Use when asked to finish or publish a completed Iqleb task: open its PR and merge it.",
        display_name: "Finish Task",
        short_description: "Publish and merge an Iqleb task",
        default_prompt: "Use $finish to open the pull request for the current task and merge it.",
        claude_extra: "argument-hint: <issue-number>\ndisable-model-invocation: true\n",
        body: BODY_FINISH,
    },
    Skill {
        name: "fragment",
        description: "Use to decide whether a task needs a release note and create the correct change fragment.",
        display_name: "Write Change Fragment",
        short_description: "Create a user-facing release-note fragment",
        default_prompt: "Use $fragment to create the correct docs/changes fragment for this task.",
        claude_extra: "argument-hint: <issue-number>\ndisable-model-invocation: true\n",
        body: BODY_FRAGMENT,
    },
    Skill {
        name: "hung-command-guard",
        description: "Use before a shell command that reads a script from stdin, hides stderr, or could run without a hard time limit.",
        display_name: "Hung Command Guard",
        short_description: "Keep a direct shell command from hanging",
        default_prompt: "Use $hung-command-guard to check a shell command for a hang before running it.",
        claude_extra: "allowed-tools:\n  - Bash\n",
        body: BODY_HUNG_COMMAND_GUARD,
    },
    Skill {
        name: "long-command-watch",
        description: "Use when running a command that may take over a minute, such as preflight, or when one hangs or stalls.",
        display_name: "Long Command Watch",
        short_description: "Run long commands with stall and error reports",
        default_prompt: "Use $long-command-watch to run a long command through the launcher that reports finish, stall and errors.",
        claude_extra: "allowed-tools:\n  - Bash\n  - Monitor\n",
        body: BODY_LONG_COMMAND_WATCH,
    },
    Skill {
        name: "parquet-fuzz",
        description: "Use after changing Parquet or fuzz code, before a related PR, or when investigating a crash or corpus seed.",
        display_name: "Parquet Fuzzing",
        short_description: "Run and interpret Parquet fuzz targets",
        default_prompt: "Use $parquet-fuzz to validate a Parquet parser or fuzzing change.",
        claude_extra: "paths:\n  - core/fuzz/**\n  - core/src/**/parquet*\n  - core/src/**/parquet*/**\n  - core/tests/**/parquet*\n  - core/tests/malformed_inputs*\n  - core/tests/malformed_inputs/**\n  - cli/tests/parquet*\n  - xtask/src/damage_replay/parquet*\nallowed-tools:\n  - Bash\n",
        body: BODY_PARQUET_FUZZ,
    },
    Skill {
        name: "pr-ready",
        description: "Use before opening or finishing a PR, pushing for CI, or claiming the merged tree is green.",
        display_name: "PR Ready",
        short_description: "Check whether an Iqleb branch is PR-ready",
        default_prompt: "Use $pr-ready to audit the current branch before opening a pull request.",
        claude_extra: "disable-model-invocation: true\nallowed-tools:\n  - Bash\n",
        body: BODY_PR_READY,
    },
    Skill {
        name: "preflight",
        description: "Use to run and report the full merged-tree checklist, or to verify a PR.",
        display_name: "Run Preflight",
        short_description: "Run the complete merged-tree verification gate",
        default_prompt: "Use $preflight to run and report the repository preflight gate.",
        claude_extra: "argument-hint: \"[--skip <step>]...\"\ndisable-model-invocation: true\n",
        body: BODY_PREFLIGHT,
    },
    Skill {
        name: "skills-refresh",
        description: "Use monthly, after a Codex or Claude Code upgrade, or to audit Iqleb agent configuration against current guidance.",
        display_name: "Refresh Agent Setup",
        short_description: "Audit agent guidance against current docs",
        default_prompt: "Use $skills-refresh to refresh this repository's agent setup against official guidance.",
        claude_extra: "disable-model-invocation: true\n",
        body: BODY_SKILLS_REFRESH,
    },
    Skill {
        name: "task",
        description: "Use to start a scoped GitHub Issue on a compliant branch.",
        display_name: "Start Task",
        short_description: "Start a scoped task on a compliant branch",
        default_prompt: "Use $task to pick up a GitHub Issue safely.",
        claude_extra: "argument-hint: <issue-number>\ndisable-model-invocation: true\n",
        body: BODY_TASK,
    },
    Skill {
        name: "update-docs",
        description: "Use when a change may make documented behavior, commands, paths, setup, examples, or status stale.",
        display_name: "Update Documentation",
        short_description: "Synchronize docs with verified behavior",
        default_prompt: "Use $update-docs to synchronize Iqleb documentation with the current implementation.",
        claude_extra: "",
        body: BODY_UPDATE_DOCS,
    },
    Skill {
        name: "verify",
        description: "Use to independently verify a branch, commit, or PR from fresh evidence and runnable checks.",
        display_name: "Independent Verification",
        short_description: "Independently verify a branch or pull request",
        default_prompt: "Use $verify to re-derive the claims made by a branch or pull request.",
        claude_extra: "argument-hint: <branch-or-pr>\ndisable-model-invocation: true\ncontext: fork\nagent: reviewer\nbackground: false\n",
        body: BODY_VERIFY,
    },
];

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let repo_root = &crate::repo_root()?;

    let mut check = false;
    for flag in args {
        match flag.as_str() {
            "--check" => check = true,
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }

    if check {
        return check_stale(repo_root);
    }

    write_all(repo_root)?;
    println!(
        "Wrote {} skills to .agents/skills and .claude/skills",
        SKILLS.len()
    );
    println!("Commit the result if it changed.");
    Ok(())
}

fn write_all(repo_root: &Path) -> Result<(), String> {
    for skill in SKILLS {
        for (path, content) in skill_outputs(repo_root, skill) {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("creating {}: {e}", parent.display()))?;
            }
            std::fs::write(&path, content)
                .map_err(|e| format!("writing {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn skill_outputs(repo_root: &Path, skill: &Skill) -> [(PathBuf, String); 3] {
    let agents_dir = repo_root.join(".agents/skills").join(skill.name);
    let claude_dir = repo_root.join(".claude/skills").join(skill.name);
    [
        (agents_dir.join("SKILL.md"), render_agents_skill_md(skill)),
        (
            agents_dir.join("agents/openai.yaml"),
            render_openai_yaml(skill),
        ),
        (claude_dir.join("SKILL.md"), render_claude_skill_md(skill)),
    ]
}

fn check_stale(repo_root: &Path) -> Result<(), String> {
    let mut drifted = Vec::new();
    for skill in SKILLS {
        for (path, rendered) in skill_outputs(repo_root, skill) {
            match std::fs::read_to_string(&path) {
                Ok(existing) if same_content(&existing, &rendered) => {}
                Ok(_) => drifted.push(format!(
                    "{} has drifted from its canonical body",
                    path.display()
                )),
                Err(_) => drifted.push(format!("{} is missing", path.display())),
            }
        }
    }
    if drifted.is_empty() {
        println!(
            "{} skills are up to date across .agents/skills and .claude/skills",
            SKILLS.len()
        );
        Ok(())
    } else {
        for line in &drifted {
            eprintln!("{line}");
        }
        Err(format!(
            "{} generated skill file(s) are stale — run `cargo xtask gen-agent-skills` and commit the result",
            drifted.len()
        ))
    }
}

fn same_content(a: &str, b: &str) -> bool {
    fn normalize(s: &str) -> String {
        s.replace("\r\n", "\n")
    }
    normalize(a) == normalize(b)
}

fn render_agents_skill_md(skill: &Skill) -> String {
    format!(
        "---\nname: {}\ndescription: {}\n---\n{MARKER_MD}\n\n{}\n",
        skill.name,
        skill.description,
        skill.body.trim(),
    )
}

fn render_claude_skill_md(skill: &Skill) -> String {
    format!(
        "---\nname: {}\ndescription: {}\n{}---\n{MARKER_MD}\n\n{}\n",
        skill.name,
        skill.description,
        skill.claude_extra,
        skill.body.trim(),
    )
}

fn render_openai_yaml(skill: &Skill) -> String {
    format!(
        "{MARKER_YAML}\ninterface:\n  display_name: \"{}\"\n  short_description: \"{}\"\n  default_prompt: \"{}\"\n",
        skill.display_name,
        skill.short_description,
        skill.default_prompt,
    )
}

#[cfg(test)]
mod tests;
