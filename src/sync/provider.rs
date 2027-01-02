//! What every AI run without a window has in common. A question is a `Request`, its answer a
//! `Reply`, and a `Provider` turns one into the other: Claude Code and Codex through their
//! command line (`impl Provider for Agent`, in `sync`), and any other source of answers
//! without the callers changing. Nothing here knows about a command line.
//!
//! Every call goes through `send`, where the space's AI rule is kept; `ask_first` adds the
//! choice of the provider.

use super::{AUTH_ERROR, PER_PROJECT, Weight};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// One question to an AI that works without a window, read-only.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The folder the question is about.
    pub folder: &'a str,
    /// The folder whose project says which account the AI runs on, when it isn't `folder`
    /// (a question asked from an empty folder). None: `folder`'s.
    pub account_of: Option<&'a str>,
    pub prompt: &'a str,
    /// The id of an earlier conversation this prompt carries on (`Reply::session`).
    pub resume: Option<&'a str>,
    /// What the AI may use, written as for Claude Code's `--allowedTools` (Codex runs
    /// read-only whatever this says, Mistral Vibe and GitHub Copilot with their own reading tools).
    pub tools: &'a str,
    /// What it may not use even so, written the same way ("": nothing more). Only Claude Code
    /// takes the list as it is; `Read` in it holds for every AI (`no_files`).
    pub denied_tools: &'a str,
    /// It only looks, whatever the person's settings allow their AI: Claude Code then has no
    /// tool but `looks::TOOLS`, its commands checked, and no MCP server of the person's. The
    /// other AIs always run read-only.
    pub looks: bool,
    /// The most exchanges the AI may take to answer.
    pub max_turns: u32,
    /// Image files to look at.
    pub images: &'a [String],
    /// How much thinking it takes: each provider picks its model accordingly.
    pub weight: Weight,
    /// The model the person chose for this question (a conversation's « IA » menu): it goes
    /// before the one the weight would pick. None: as the weight says.
    pub model: Option<&'a str>,
    /// Longest the AI may take before it is stopped.
    pub limit: Duration,
    /// Whether the AI may search the web, for those that can (`web::searches`); None: as
    /// `tools` and its own settings say.
    pub web: Option<bool>,
    /// The project (its page's id) whose history Claude Code and Codex may search, with the only
    /// MCP server they get then (`mcp::HISTORY_OF`).
    pub history: Option<&'a str>,
    /// It may read the person's whole space the same way (`mcp::LOOK`); not with `history`.
    pub space: bool,
    /// What the AI opens is wanted with its answer (`Reply::reads`).
    pub follow: bool,
}

impl<'a> Request<'a> {
    /// A full question with no tool, no image and one exchange: set what it needs.
    pub fn new(folder: &'a str, prompt: &'a str) -> Self {
        Request {
            folder,
            account_of: None,
            prompt,
            resume: None,
            tools: "",
            denied_tools: "",
            looks: false,
            max_turns: 1,
            images: &[],
            weight: Weight::Full,
            model: None,
            limit: PER_PROJECT,
            web: None,
            history: None,
            space: false,
            follow: false,
        }
    }

    /// Whether reading files is refused (`Read` in `denied_tools`): the AI then gets no tool
    /// at all, whoever answers, but what it takes to look at `images`, and those of `web`,
    /// `history` and `space`.
    pub fn no_files(&self) -> bool {
        self.denied_tools.split(',').any(|t| t == "Read")
    }

    /// What Orchestra's own server gives the AI, the only one it gets then.
    pub(crate) fn given(&self) -> Option<crate::auto::Given<'a>> {
        use crate::auto::Given;
        self.history.map(Given::History).or(self.space.then_some(Given::Space))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub text: String,
    /// A short account of the run (« terminé en 42 s »).
    pub report: String,
    /// The conversation's id, when it can be carried on.
    pub session: Option<String>,
    /// What the AI opened to answer, when asked for (`Request::follow`) and told by its program.
    pub reads: Vec<super::reads::Read>,
}

pub trait Provider {
    /// A stable name (`claude-code`, `codex`…): what the space's AI rule and `prefer` name.
    fn id(&self) -> &str;
    /// The name shown to the person.
    fn label(&self) -> &str;
    /// Answer `request`, stopping when `cancel` is set. An error is a message people can act
    /// on. Call it through `send` or `ask_first`, never directly.
    fn run(&self, request: &Request, cancel: &AtomicBool) -> Result<Reply, String>;
}

/// Why the space doesn't allow this provider, if it doesn't.
fn refusal(provider: &dyn Provider) -> Option<String> {
    crate::space::refusal(provider.id(), provider.label())
}

/// Send a request to this provider, if the space allows it.
pub fn send(
    provider: &dyn Provider,
    request: &Request,
    cancel: &AtomicBool,
) -> Result<Reply, String> {
    match refusal(provider) {
        Some(why) => Err(why),
        None => provider.run(request, cancel),
    }
}

/// An answer that says something, or the error to show instead.
pub fn answered(reply: Reply) -> Result<Reply, String> {
    if reply.text.trim().is_empty() {
        return Err(crate::tr!("l'IA n'a rien répondu", "the AI answered nothing").into());
    }
    Ok(reply)
}

/// Ask one of these providers: `prefer` when it is there and allowed, else the first allowed
/// one. When Claude Code can't renew its sign-in, the other allowed providers are asked in
/// turn, in the order given, and the first to answer does; none does: the first error is the
/// one returned. Returns the answer and who gave it.
pub fn ask_first<'p, P: Provider>(
    providers: &'p [P],
    prefer: Option<&str>,
    request: &Request,
) -> Result<(Reply, &'p P), String> {
    ask_first_until(providers, prefer, request, &AtomicBool::new(false))
}

/// `ask_first`, stopping when `cancel` is set.
pub fn ask_first_until<'p, P: Provider>(
    providers: &'p [P],
    prefer: Option<&str>,
    request: &Request,
    cancel: &AtomicBool,
) -> Result<(Reply, &'p P), String> {
    // Only the AIs the space allows; none: say why.
    let allowed: Vec<&P> = providers.iter().filter(|p| refusal(*p).is_none()).collect();
    let Some(first) = allowed
        .iter()
        .copied()
        .find(|p| Some(p.id()) == prefer)
        .or_else(|| allowed.first().copied())
    else {
        return Err(providers.iter().find_map(|p| refusal(p)).unwrap_or_else(|| {
            crate::tr!(
                "Aucune IA (Claude Code, Codex, Mistral Vibe, GitHub Copilot) n'a été trouvée sur cette machine : installez-en une (Paramètres › IA) ou choisissez un modèle (Ollama…) dans Paramètres › Assistants.",
                "No AI (Claude Code, Codex, Mistral Vibe, GitHub Copilot) was found on this computer: install one (Settings › AI) or choose a model (Ollama…) in Settings › Assistants."
            )
            .into()
        }));
    };
    let ask = |p: &'p P| {
        send(p, request, cancel)
            .and_then(answered)
            .map(|reply| (reply, p))
    };
    let result = ask(first);
    if matches!(&result, Err(e) if e == AUTH_ERROR)
        && let Some(other) = allowed
            .iter()
            .copied()
            .filter(|p| p.id() != first.id())
            .find_map(|p| ask(p).ok())
    {
        return Ok(other);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fake {
        id: &'static str,
        answer: Result<&'static str, &'static str>,
        asked: Cell<u32>,
    }

    impl Provider for Fake {
        fn id(&self) -> &str {
            self.id
        }
        fn label(&self) -> &str {
            self.id
        }
        fn run(&self, _: &Request, _: &AtomicBool) -> Result<Reply, String> {
            self.asked.set(self.asked.get() + 1);
            self.answer
                .map(|a| Reply {
                    text: a.into(),
                    ..Reply::default()
                })
                .map_err(String::from)
        }
    }

    fn fake(id: &'static str, answer: Result<&'static str, &'static str>) -> Fake {
        Fake {
            id,
            answer,
            asked: Cell::new(0),
        }
    }

    /// Who answered and what, or the error.
    fn who(providers: &[Fake], prefer: Option<&str>) -> Result<(String, String), String> {
        ask_first(providers, prefer, &Request::new("/x", "?"))
            .map(|(r, p)| (p.id.to_string(), r.text))
    }

    fn ok(id: &str, text: &str) -> Result<(String, String), String> {
        Ok((id.into(), text.into()))
    }

    #[test]
    fn the_preferred_provider_answers_else_the_first() {
        let all = [fake("claude-code", Ok("a")), fake("local", Ok("b"))];
        assert_eq!(who(&all, Some("local")), ok("local", "b"));
        assert_eq!(who(&all, None), ok("claude-code", "a"));
        assert_eq!(who(&all, Some("codex")), ok("claude-code", "a"));
        assert!(who(&[], None).unwrap_err().contains("Codex"));
    }

    /// The « AI for small tasks » setting decides who answers: it goes before the caller's
    /// own preference, automatic leaves that preference, and an absent AI lets another answer.
    #[test]
    fn the_ai_chosen_for_small_tasks_answers() {
        use crate::model::Settings;
        use crate::sessions::Tool;
        let all = [fake("claude-code", Ok("a")), fake("codex", Ok("b"))];
        let asked = |choice: &str, prefer: Option<Tool>, providers: &[Fake]| {
            let s = Settings {
                small_tasks_ai: choice.into(),
                ..Settings::default()
            };
            who(providers, s.small_tasks_agent(prefer).map(Tool::name))
        };
        assert_eq!(asked("codex", Some(Tool::ClaudeCode), &all), ok("codex", "b"));
        assert_eq!(asked("codex", None, &all), ok("codex", "b"));
        assert_eq!(asked("claude-code", Some(Tool::Codex), &all), ok("claude-code", "a"));
        assert_eq!(asked("", Some(Tool::Codex), &all), ok("codex", "b"));
        assert_eq!(asked("", None, &all), ok("claude-code", "a"));
        // Unknown to this version: automatic.
        assert_eq!(asked("autre", Some(Tool::Codex), &all), ok("codex", "b"));
        // Codex chosen but not installed: Claude Code answers.
        let only_claude = [fake("claude-code", Ok("a"))];
        assert_eq!(asked("codex", None, &only_claude), ok("claude-code", "a"));
    }

    #[test]
    fn another_ai_answers_when_claude_code_cannot_sign_in() {
        for other in ["codex", "local"] {
            let all = [fake("claude-code", Err(AUTH_ERROR)), fake(other, Ok("b"))];
            assert_eq!(who(&all, Some("claude-code")), ok(other, "b"));
            assert_eq!(who(&all, None), ok(other, "b"));
        }
        // They are asked in turn until one says something, and not the ones after it.
        let all = [
            fake("claude-code", Err(AUTH_ERROR)),
            fake("codex", Err("panne")),
            fake("vibe", Ok("  ")),
            fake("local", Ok("d")),
            fake("autre", Ok("e")),
        ];
        assert_eq!(who(&all, None), ok("local", "d"));
        assert_eq!(all.each_ref().map(|p| p.asked.get()), [1, 1, 1, 1, 0]);
        // Preferred and not first in the list: the ones before it are backups too.
        let all = [fake("local", Ok("a")), fake("claude-code", Err(AUTH_ERROR))];
        assert_eq!(who(&all, Some("claude-code")), ok("local", "a"));
        // All failing too, or answering nothing: Claude Code's own error is the one shown.
        let all = [
            fake("claude-code", Err(AUTH_ERROR)),
            fake("codex", Err("panne")),
            fake("local", Ok("  ")),
        ];
        assert_eq!(who(&all, None), Err(AUTH_ERROR.into()));
        assert_eq!(all.each_ref().map(|p| p.asked.get()), [1, 1, 1]);
    }

    #[test]
    fn another_error_or_an_empty_answer_goes_back_as_it_is() {
        let all = [fake("claude-code", Err("panne")), fake("codex", Ok("b"))];
        assert_eq!(who(&all, None), Err("panne".into()));
        assert_eq!(all[1].asked.get(), 0);
        let all = [fake("claude-code", Ok(" \n"))];
        assert!(who(&all, None).is_err());
    }
}
