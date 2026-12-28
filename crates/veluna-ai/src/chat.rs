//! A conversation: the question, the answer, and the actions in between.

use crate::{
    Assistant, Call, Fault, Finish, Ledger, Outcome, Progress, Request, Stop, Tool, Turn,
    actions::{self, Action, Gate, Reason},
};

/// Answers in a row that ask for actions. A model going in circles ends here.
const MOST_ROUNDS: usize = 8;

/// What an action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    /// For the model: what came of it.
    pub text: String,
    /// What takes it back, for the "Undo" button.
    pub undo: Option<Action>,
}

/// The side of the conversation that has a screen. Called on the
/// conversation's own thread.
pub trait Desk {
    fn progress(&mut self, progress: Progress);
    /// Asks the user and waits for the answer. Closing the question is a no,
    /// and so is `stop`.
    fn allows(&mut self, action: &Action, reason: Reason, stop: &Stop) -> bool;
    fn perform(&mut self, action: &Action) -> Result<Done, String>;
}

#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub finish: Finish,
    /// What was done, in order.
    pub done: Vec<(Action, Done)>,
}

pub struct Chat {
    pub turns: Vec<Turn>,
    pub gate: Gate,
    system: String,
    tools: Vec<Tool>,
}

impl Chat {
    /// `system` says who the assistant is and which language it answers in.
    #[must_use]
    pub fn new(system: String) -> Self {
        Self {
            turns: Vec::new(),
            gate: Gate::default(),
            system,
            tools: actions::catalogue(),
        }
    }

    pub fn ask(&mut self, question: String) {
        self.turns.push(Turn::User(question));
    }

    /// Answers the last question. After a fault the conversation is as it
    /// was, so calling it again is "Try again"; actions already done are part
    /// of it and are not done twice.
    pub fn answer(
        &mut self,
        assistant: &dyn Assistant,
        (model, longest_answer): (&str, u32),
        ledger: &Ledger,
        desk: &mut dyn Desk,
        stop: &Stop,
    ) -> Result<Answer, Fault> {
        let mut done = Vec::new();
        for _ in 0..MOST_ROUNDS {
            if stop.stopped() {
                return Ok(Answer {
                    finish: Finish::Stopped,
                    done,
                });
            }
            if ledger.full() {
                return Err(Fault::MonthlyLimit);
            }
            let request = Request {
                model,
                system: &self.system,
                turns: &self.turns,
                tools: &self.tools,
                longest_answer,
            };
            let reply = assistant.answer(&request, stop, &mut |step| desk.progress(step))?;
            // A disk that is full must not lose the answer.
            let _ = ledger.add(assistant.service(), reply.spent);
            let calls = reply.calls.clone();
            self.turns.push(Turn::Assistant {
                text: reply.text,
                calls: reply.calls,
                blocks: reply.blocks,
            });
            if calls.is_empty() {
                // Asking for actions without naming any is an end too.
                let finish = match reply.finish {
                    Finish::Calls => Finish::Complete,
                    finish => finish,
                };
                return Ok(Answer { finish, done });
            }
            // Every call gets its result, even after a stop: without them
            // the services refuse the rest of the conversation.
            let results = calls
                .iter()
                .map(|call| self.perform(call, desk, stop, &mut done))
                .collect();
            self.turns.push(Turn::Results(results));
        }
        Ok(Answer {
            finish: Finish::Cut,
            done,
        })
    }

    fn perform(
        &mut self,
        call: &Call,
        desk: &mut dyn Desk,
        stop: &Stop,
        done: &mut Vec<(Action, Done)>,
    ) -> Outcome {
        let result = if stop.stopped() {
            Err("The user stopped before this was done.".to_owned())
        } else {
            Action::read(call).and_then(|action| {
                if let Some(reason) = self.gate.asks(&action)
                    && !(desk.allows(&action, reason, stop) && !stop.stopped())
                {
                    return Err("The user said no. Do not try it another way.".to_owned());
                }
                let result = desk.perform(&action)?;
                self.gate.done(&action);
                let text = result.text.clone();
                done.push((action, result));
                Ok(text)
            })
        };
        let failed = result.is_err();
        Outcome {
            call: call.id.clone(),
            text: result.unwrap_or_else(|error| error),
            failed,
        }
    }
}
