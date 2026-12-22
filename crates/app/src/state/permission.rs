use std::collections::BTreeSet;

use serde_json::{Map, Value};
use zaseo_paseo::{Permission, PermissionBehavior, PermissionDetail, PermissionResponse, Question};

/// The answer being put together for a permission request.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionForm {
    pub agent_id: String,
    pub permission: Permission,
    pub detail: PermissionDetail,
    question: usize,
    choice: usize,
    answers: Vec<Answer>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Answer {
    chosen: BTreeSet<usize>,
    typed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub description: Option<String>,
    pub is_chosen: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Confirmed {
    /// There are more questions.
    Continue,
    /// The user wants to type an answer.
    TypeAnswer,
    Respond(PermissionResponse),
}

const DEFAULT_ACTIONS: [(&str, PermissionBehavior); 2] = [
    ("Allow", PermissionBehavior::Allow),
    ("Deny", PermissionBehavior::Deny),
];

impl PermissionForm {
    pub fn new(agent_id: String, permission: Permission) -> Self {
        let detail = permission.detail();
        let question_count = match &detail {
            PermissionDetail::Questions(questions) => questions.len(),
            _ => 0,
        };
        Self {
            agent_id,
            permission,
            detail,
            question: 0,
            choice: 0,
            answers: vec![Answer::default(); question_count],
        }
    }

    pub fn choice(&self) -> usize {
        self.choice
    }

    /// The current question's index, out of how many.
    pub fn question(&self) -> Option<(usize, &Question)> {
        match &self.detail {
            PermissionDetail::Questions(questions) => {
                Some((self.question, questions.get(self.question)?))
            }
            _ => None,
        }
    }

    pub fn question_count(&self) -> usize {
        self.answers.len()
    }

    pub fn choices(&self) -> Vec<Choice> {
        let Some((_, question)) = self.question() else {
            return self
                .actions()
                .into_iter()
                .map(|(_, label, _)| Choice {
                    label,
                    description: None,
                    is_chosen: false,
                })
                .collect();
        };
        let answer = self.answers.get(self.question);
        let mut choices: Vec<Choice> = question
            .options
            .iter()
            .enumerate()
            .map(|(index, option)| Choice {
                label: option.label.clone(),
                description: option.description.clone(),
                is_chosen: answer.is_some_and(|answer| answer.chosen.contains(&index)),
            })
            .collect();
        let typed = answer.and_then(|answer| answer.typed.clone());
        choices.push(Choice {
            is_chosen: typed.is_some(),
            label: typed.unwrap_or_else(|| "Something else…".to_string()),
            description: None,
        });
        choices
    }

    fn actions(&self) -> Vec<(Option<String>, String, PermissionBehavior)> {
        if self.permission.actions.is_empty() {
            return DEFAULT_ACTIONS
                .map(|(label, behavior)| (None, label.to_string(), behavior))
                .to_vec();
        }
        let actions = self.permission.actions.iter();
        actions
            .map(|action| {
                (
                    Some(action.id.clone()),
                    action.label.clone(),
                    action.behavior,
                )
            })
            .collect()
    }

    pub fn move_choice(&mut self, is_down: bool, steps: usize) {
        let last = self.choices().len().saturating_sub(1);
        self.choice = if is_down {
            self.choice.saturating_add(steps).min(last)
        } else {
            self.choice.saturating_sub(steps)
        };
    }

    pub fn select(&mut self, choice: usize) {
        self.choice = choice.min(self.choices().len().saturating_sub(1));
    }

    pub fn move_question(&mut self, is_next: bool) {
        let last = self.question_count().saturating_sub(1);
        self.question = if is_next {
            (self.question + 1).min(last)
        } else {
            self.question.saturating_sub(1)
        };
        self.choice = 0;
    }

    /// Marks an option of a question that takes several.
    pub fn toggle(&mut self) -> Option<Confirmed> {
        let (index, question) = self.question()?;
        if self.choice >= question.options.len() {
            return Some(Confirmed::TypeAnswer);
        }
        let takes_several = question.multi_select;
        let choice = self.choice;
        let answer = self.answers.get_mut(index)?;
        if !takes_several {
            answer.chosen.clear();
            answer.typed = None;
        }
        if !answer.chosen.remove(&choice) {
            answer.chosen.insert(choice);
        }
        None
    }

    pub fn type_answer(&mut self, text: String) -> Confirmed {
        let takes_several = self
            .question()
            .is_some_and(|(_, question)| question.multi_select);
        if let Some(answer) = self.answers.get_mut(self.question) {
            if !takes_several {
                answer.chosen.clear();
            }
            answer.typed = Some(text);
        }
        self.advance()
    }

    pub fn confirm(&mut self) -> Confirmed {
        let Some((index, question)) = self.question() else {
            return Confirmed::Respond(self.respond_to_action());
        };
        let is_typing = self.choice >= question.options.len();
        let takes_several = question.multi_select;
        let answer = self.answers.get(index);
        let has_answer =
            answer.is_some_and(|answer| !answer.chosen.is_empty() || answer.typed.is_some());
        if is_typing && !(takes_several && has_answer) {
            return Confirmed::TypeAnswer;
        }
        if !takes_several {
            self.answers.get_mut(index).map(std::mem::take);
            self.toggle();
        } else if !has_answer {
            self.toggle();
        }
        self.advance()
    }

    fn advance(&mut self) -> Confirmed {
        let unanswered = self
            .answers
            .iter()
            .position(|answer| answer.chosen.is_empty() && answer.typed.is_none());
        match unanswered {
            Some(question) => {
                self.question = question;
                self.choice = 0;
                Confirmed::Continue
            }
            None => Confirmed::Respond(PermissionResponse::Allow {
                action_id: None,
                updated_input: Some(self.answered_input()),
            }),
        }
    }

    fn respond_to_action(&self) -> PermissionResponse {
        match self.actions().into_iter().nth(self.choice) {
            Some((action_id, _, PermissionBehavior::Allow)) => PermissionResponse::Allow {
                action_id,
                updated_input: None,
            },
            Some((action_id, _, PermissionBehavior::Deny)) => PermissionResponse::Deny {
                action_id,
                message: None,
            },
            None => PermissionResponse::Deny {
                action_id: None,
                message: None,
            },
        }
    }

    /// The request's input with the answers added, keyed by question header.
    fn answered_input(&self) -> Value {
        let PermissionDetail::Questions(questions) = &self.detail else {
            return self.permission.input.clone();
        };
        let mut answers = Map::new();
        for (question, answer) in questions.iter().zip(&self.answers) {
            let labels = answer
                .chosen
                .iter()
                .filter_map(|index| question.options.get(*index))
                .map(|option| option.label.as_str());
            let labels: Vec<&str> = labels.chain(answer.typed.as_deref()).collect();
            answers.insert(question.header.clone(), labels.join(", ").into());
        }
        let mut input = self
            .permission
            .input
            .as_object()
            .cloned()
            .unwrap_or_default();
        input.insert("answers".to_string(), Value::Object(answers));
        Value::Object(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn form(value: Value) -> PermissionForm {
        PermissionForm::new("agent".into(), serde_json::from_value(value).unwrap())
    }

    fn questions() -> PermissionForm {
        form(
            json!({"id": "p", "name": "AskUserQuestion", "input": {"questions": [
                {"question": "Which?", "header": "Pick", "options": [{"label": "A"}, {"label": "B"}]},
                {"question": "What?", "header": "Many", "multiSelect": true,
                 "options": [{"label": "X"}, {"label": "Y"}]},
            ]}}),
        )
    }

    fn answers(confirmed: Confirmed) -> Value {
        let Confirmed::Respond(PermissionResponse::Allow {
            updated_input: Some(input),
            ..
        }) = confirmed
        else {
            panic!("expected answers, got {confirmed:?}");
        };
        assert!(input.get("questions").is_some());
        input["answers"].clone()
    }

    #[test]
    fn questions_are_answered_one_after_another() {
        let mut form = questions();
        form.move_choice(true, 1);
        assert_eq!(form.confirm(), Confirmed::Continue);
        assert_eq!(form.question().unwrap().0, 1);
        form.toggle();
        form.move_choice(true, 1);
        form.toggle();
        assert_eq!(
            answers(form.confirm()),
            json!({"Pick": "B", "Many": "X, Y"})
        );
    }

    #[test]
    fn an_answer_can_be_typed() {
        let mut form = questions();
        form.move_choice(true, 9);
        assert_eq!(form.confirm(), Confirmed::TypeAnswer);
        assert_eq!(form.type_answer("mine".into()), Confirmed::Continue);
        assert_eq!(
            answers(form.confirm()),
            json!({"Pick": "mine", "Many": "X"})
        );
    }

    #[test]
    fn an_earlier_answer_can_be_changed() {
        let mut form = questions();
        form.confirm();
        form.move_question(false);
        form.move_choice(true, 1);
        assert_eq!(form.confirm(), Confirmed::Continue);
        assert_eq!(answers(form.confirm()), json!({"Pick": "B", "Many": "X"}));
    }

    #[test]
    fn a_tool_offers_the_daemons_actions_or_allow_and_deny() {
        let mut plain = form(json!({"id": "p", "name": "Bash", "input": {"command": "ls"}}));
        plain.move_choice(true, 1);
        assert_eq!(
            plain.confirm(),
            Confirmed::Respond(PermissionResponse::Deny {
                action_id: None,
                message: None
            })
        );
        let mut custom = form(json!({"id": "p", "name": "Bash", "input": {}, "actions": [
            {"id": "always", "label": "Always", "behavior": "allow"}
        ]}));
        assert_eq!(custom.choices()[0].label, "Always");
        assert_eq!(
            custom.confirm(),
            Confirmed::Respond(PermissionResponse::Allow {
                action_id: Some("always".into()),
                updated_input: None
            })
        );
    }
}
