//! Settings › IA › Assistants: who fills projects in, suggests their steps and chats about
//! them, the model behind an API they may use, and the AI of the small tasks.

use super::*;

impl NotesApp {
    /// « Assistants »: who fills projects in, suggests their steps and chats about them, the
    /// model behind an API they may use, and the AI of the small tasks.
    pub(super) fn tab_assistants(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Assistants", "Assistants"),
            crate::tr!(
                "Les IA qui remplissent vos projets, suggèrent leurs étapes et en discutent avec vous",
                "The AIs that fill your projects in, suggest their steps and chat about them with you"
            ),
            t,
        );
        self.text_model_settings(ui, t, l);
        self.small_tasks_settings(ui, t, l);
    }

    /// Who fills projects in, who suggests their steps and who talks with the person about a
    /// project, each on its own: automatic, an AI of this computer on the person's subscription
    /// (Claude Code, Codex, Mistral Vibe, GitHub Copilot CLI), or the model set below.
    fn task_ai_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::model::{AiTask, TaskAi};
        section(
            ui,
            crate::tr!("Qui fait quoi", "Who does what"),
            t,
            l,
        );
        let options = TaskAi::all();
        let labels: Vec<&str> = options
            .iter()
            .map(|o| match o {
                TaskAi::Auto => crate::tr!("Automatique", "Automatic"),
                TaskAi::Agent(tool) => tool.label(),
                TaskAi::Model => crate::tr!("Le modèle ci-dessous", "The model below"),
            })
            .collect();
        for task in AiTask::ALL {
            let (title, help) = match task {
                AiTask::Fill => (
                    crate::tr!("Remplir avec l'IA", "Fill in with the AI"),
                    crate::tr!(
                        "Écrit l'état des lieux, le statut et le regard extérieur, aussi à l'ajout d'un projet.",
                        "Writes the state of play, the status and the outside view, also when a project is added."
                    ),
                ),
                AiTask::Steps => (
                    crate::tr!("Suggérer des tâches", "Suggest tasks"),
                    crate::tr!(
                        "Propose des étapes depuis le dossier du projet, ou depuis un texte collé.",
                        "Proposes steps from the project's folder, or from a pasted text."
                    ),
                ),
                AiTask::Chat => (
                    crate::tr!("Discussion", "Chat"),
                    crate::tr!(
                        "Répond à vos questions sur un projet sans code, sans rien modifier. La discussion d'un projet choisit son IA dans son menu « IA ».",
                        "Answers your questions about a project without code, changing nothing. A project's chat chooses its AI in its « AI » menu."
                    ),
                ),
            };
            let current = options
                .iter()
                .position(|o| *o == self.ws.settings.task_ai(task))
                .unwrap_or(0);
            let mut picked = None;
            row(ui, title, help, t, |ui| {
                let id = match task {
                    AiTask::Fill => "task-ai-fill",
                    AiTask::Steps => "task-ai-steps",
                    AiTask::Chat => "task-ai-chat",
                };
                picked = dropdown(ui, id, &labels, current, t, l)
            });
            if let Some(i) = picked
                && i != current
            {
                self.ws.settings.set_task_ai(task, options[i]);
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Les IA de cet ordinateur passent par votre abonnement et lisent le dossier du projet sans rien modifier.",
                    "This computer's AIs go through your subscription and read the project's folder without changing anything."
                ))
                .size(crate::app::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        more(
            ui,
            "assistants",
            crate::tr!(
                "Claude Code, Codex, Mistral Vibe et GitHub Copilot passent par leur programme, sur votre abonnement : pas de clé API. Mistral Vibe et Copilot restent en lecture seule stricte. Automatique : le modèle ci-dessous s'il y en a un, sinon une IA de cet ordinateur, celle qui a travaillé sur le projet d'abord. Une IA choisie mais absente : une autre répond.\n\nCes choix ne règlent pas les sessions autonomes : l'IA qui travaille seule se choisit sur chaque projet (« Réglages de lancement… » dans son menu « … ») et sur chaque étape (« Confiée à »).",
                "Claude Code, Codex, Mistral Vibe and GitHub Copilot go through their own program, on your subscription: no API key. Mistral Vibe and Copilot stay strictly read-only. Automatic: the model below if there is one, else an AI of this computer, the one that worked on the project first. An AI chosen but absent: another one answers.\n\nThese choices don't set the autonomous sessions: the AI that works alone is chosen on each project (« Launch settings… » in its « … » menu) and on each step (« Entrusted to »)."
            ),
            t,
        );
    }

    /// The model behind an OpenAI-compatible address (Ollama, Mistral's API…) that the tasks
    /// set to it (or to automatic) use, with its name, address and key.
    fn text_model_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::sync::openai::{OpenAi, Service};
        self.task_ai_settings(ui, t, l);
        section(
            ui,
            crate::tr!(
                "Modèle par API (facultatif)",
                "Model through an API (optional)"
            ),
            t,
            l,
        );
        let before = self.ws.settings.text_model.clone();
        let mut choice = before.clone();
        let service = Service::from_id(&choice.service);
        let mut choices = vec![crate::tr!("Aucun", "None")];
        choices.extend(Service::ALL.map(|s| match s {
            Service::Ollama => crate::tr!("Ollama (modèle local)", "Ollama (local model)"),
            Service::Mistral => crate::tr!("Mistral (clé API)", "Mistral (API key)"),
            Service::Other => crate::tr!("Autre serveur compatible OpenAI", "Other OpenAI-compatible server"),
        }));
        let current = service
            .and_then(|s| Service::ALL.iter().position(|x| *x == s))
            .map_or(0, |i| i + 1);
        row(
            ui,
            crate::tr!("Service", "Service"),
            crate::tr!(
                "Pour les fonctions réglées sur « Le modèle ci-dessous » ou « Automatique ». Orchestra envoie à son serveur un résumé du projet.",
                "For the functions set to « The model below » or « Automatic ». Orchestra sends its server a summary of the project."
            ),
            t,
            |ui| {
                if let Some(i) = dropdown(ui, "text-model", &choices, current, t, l)
                    && i != current
                {
                    // The model and address typed were the other service's.
                    choice = crate::model::TextModel {
                        service: i
                            .checked_sub(1)
                            .map(|i| Service::ALL[i].id().to_string())
                            .unwrap_or_default(),
                        ..Default::default()
                    };
                }
            },
        );
        more(
            ui,
            "text-model",
            crate::tr!(
                "Un tel modèle ne lit pas le dossier : Orchestra envoie à son serveur le titre et les étapes du projet, les noms des fichiers, l'état de git, le début du README et de quelques fichiers (jamais les fichiers cachés), ou le texte et les images que vous donnez. Pour la discussion, il reçoit aussi vos messages, l'état des lieux et le texte de la page du projet.",
                "Such a model doesn't read the folder: Orchestra sends its server the project's title and steps, the file names, the git state, the beginning of the README and of a few files (never hidden ones), or the text and images you give. For the chat, it also gets your messages, the state of play and the text of the project's page."
            ),
            t,
        );
        if let Some(service) = service.filter(|_| choice.service == before.service) {
            row(
                ui,
                crate::tr!("Modèle", "Model"),
                match service {
                    Service::Ollama => crate::tr!(
                        "Son nom, tel que « ollama list » l'affiche. Pour une image jointe, il doit savoir les lire. Sa fenêtre de contexte est souvent petite : Orchestra ne lui envoie qu'un court résumé du projet.",
                        "Its name, as « ollama list » shows it. For a joined image, it has to be able to read them. Its context window is often small: Orchestra only sends it a short summary of the project."
                    ),
                    _ => crate::tr!(
                        "Son nom, tel que le serveur l'attend.",
                        "Its name, as the server expects it."
                    ),
                },
                t,
                |ui| {
                    let hint = match service {
                        Service::Ollama => "qwen3",
                        Service::Mistral => "mistral-small-latest",
                        Service::Other => "",
                    };
                    ui.add(field(&mut choice.model, hint, 240.0, t, l));
                },
            );
            if service != Service::Mistral {
                row(
                    ui,
                    crate::tr!("Adresse", "Address"),
                    match service {
                        Service::Ollama => crate::tr!(
                            "Vide : Ollama sur cet ordinateur.",
                            "Empty: Ollama on this computer."
                        ),
                        _ => crate::tr!(
                            "L'adresse qui précède « /chat/completions ».",
                            "The address that comes before « /chat/completions »."
                        ),
                    },
                    t,
                    |ui| {
                        let hint = match service.default_url() {
                            "" => "http://localhost:1234/v1",
                            url => url,
                        };
                        ui.add(field(&mut choice.url, hint, 240.0, t, l));
                    },
                );
            }
            if let Some(var) = service.key_var() {
                self.model_key_row(ui, var, service, t, l);
            }
            // What would stop a request, said here rather than at the first one.
            if let Some(model) = OpenAi::chosen(&choice)
                && let Err(why) = model.check()
            {
                let orange = crate::app::style::hues(ui).orange;
                ui.label(RichText::new(why).size(13.0).color(orange));
            }
        }
        if choice != before {
            self.ws.settings.text_model = choice;
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// Which AI does the small tasks: Orchestra's own choice, or one the person names.
    fn small_tasks_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(ui, crate::tr!("Petites tâches", "Small tasks"), t, l);
        let choices = small_tasks_choices();
        let labels: Vec<&str> = choices.iter().map(|(_, label)| *label).collect();
        // An id this version doesn't know reads as automatic, and stays until another choice.
        let current = choices
            .iter()
            .position(|(id, _)| *id == self.ws.settings.small_tasks_ai)
            .unwrap_or(0);
        let mut picked = None;
        row(
            ui,
            crate::tr!("IA pour les petites tâches", "AI for small tasks"),
            crate::tr!(
                "Pour décrire un enregistrement du code (commit), écrire les notes de version, comparer des skills et découper un texte en tâches, avant le modèle par API. Automatique : Orchestra choisit parmi les IA de cet ordinateur ; une IA choisie mais absente est remplacée.",
                "To describe a saving of the code (commit), write release notes, compare skills and split a text into tasks, before the API model. Automatic: Orchestra picks among this computer's AIs; a chosen AI that isn't there is replaced."
            ),
            t,
            |ui| picked = dropdown(ui, "small-tasks-ai", &labels, current, t, l),
        );
        if let Some(i) = picked {
            self.ws.settings.small_tasks_ai = choices[i].0.to_string();
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// The API key of a model's service: typed once, then kept out of sight in the Keychain.
    fn model_key_row(
        &mut self,
        ui: &mut egui::Ui,
        var: &str,
        service: crate::sync::openai::Service,
        t: &Tone,
        l: &Look,
    ) {
        use crate::sync::openai::Service;
        let kept = !crate::secret::api_key(var).is_empty();
        let desc = match (service, kept) {
            (_, false) if service == Service::Mistral => crate::tr!(
                "Gardée dans le trousseau, jamais dans vos données.",
                "Kept in the Keychain, never in your data."
            ),
            (_, false) => crate::tr!(
                "Seulement si le serveur en demande une. Gardée dans le trousseau.",
                "Only if the server asks for one. Kept in the Keychain."
            ),
            (Service::Mistral, true) => crate::tr!(
                "Une clé est enregistrée. Elle n'est envoyée qu'à Mistral.",
                "A key is saved. It is only sent to Mistral."
            ),
            (_, true) => crate::tr!(
                "Une clé est enregistrée. Elle est envoyée à l'adresse ci-dessus.",
                "A key is saved. It is sent to the address above."
            ),
        };
        self.key_field(ui, var, kept, crate::tr!("Clé API", "API key"), desc, t, l);
    }
}
