//! Whether an answer still counts. That is two questions: one is about the person who gave it, the
//! other about the agent that has to get it. A push answers a request only if it came after the agent
//! got it. With evidence, that push sends the request back to the person, while `twoup reply` goes on
//! giving it until there is new evidence; on somebody else's pull request, a push after approving takes
//! the approval away for both. Facts only. Nothing here reads or writes.

use crate::inbox::{Decision, Verdict};

/// Whether the agent has a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Got {
    No,
    /// The person copied it to give it by hand, or its note is from 0.1.0, which didn't say. It may
    /// still have to be read before new evidence, but a push is taken for its answer.
    Perhaps,
    /// It read it, or it was sent to it.
    Yes,
    /// It is somebody else's pull request. Its author has what was said on GitHub, and may never read
    /// it here.
    OnGitHub,
}

/// What is known now about the pull request that was answered.
#[derive(Clone, Debug)]
pub struct Known {
    /// The revision of the agent's evidence. 0 without any.
    pub revision: u32,
    /// The commit it is at, or nothing if it is no longer listed. An error if that can't be told.
    pub head: Result<Option<String>, ()>,
    /// It was merged or closed on GitHub.
    pub ended: bool,
    pub got: Got,
    /// The commit it was at when the agent got the request, if that was seen. New commits up to then
    /// are not its answer. Only this one is kept: going back to an earlier one counts as a push.
    pub since: Option<String>,
}

impl Known {
    /// Whether an answer still counts for the person, who otherwise has to look again. While a request
    /// does, the pull request waits for its agent.
    pub fn counts(&self, d: &Decision) -> bool {
        let holds = match &d.head {
            Some(_) if asks(d) => self.stands(d),
            None if asks(d) => !self.ended,
            // An approval outlives the pull request, and new commits on your own. One that was merged
            // gets no more of them, so with others it is a different pull request.
            Some(head) if d.merged || self.got == Got::OnGitHub => !matches!(&self.head, Ok(Some(now)) if now != head),
            _ => true,
        };
        d.revision == self.revision && holds
    }

    /// Whether the agent is given this answer when it asks for it.
    pub fn gives(&self, d: &Decision) -> bool {
        if d.revision != self.revision {
            return false;
        }
        if d.merged {
            return true;
        }
        if self.revision == 0 {
            return self.stands(d);
        }
        // With evidence, a request stays until new evidence or the PR ends; an approval follows the
        // same rule as the window, so new commits on somebody else's PR take it away here too.
        if asks(d) { !self.ended } else { self.counts(d) }
    }

    /// Whether the agent still has to get this request, before it can send new evidence.
    pub fn missing(&self, d: &Decision) -> bool {
        asks(d) && self.gives(d) && !matches!(self.got, Got::Yes | Got::OnGitHub)
    }

    /// It is open, and no push answered this. A push only answers a request the agent may have had, and
    /// not if it was there already when the agent got it. Not being listed is no push after approving:
    /// somebody else's pull request leaves the list once it is approved.
    fn stands(&self, d: &Decision) -> bool {
        let before = |head: &String| owed(d, self.got) || self.got == Got::Yes && self.since.as_ref() == Some(head);
        let gone = !asks(d) && self.head == Ok(None);
        !self.ended && (gone || self.head.as_ref().map_or(true, |head| *head == d.head || head.as_ref().is_some_and(before)))
    }
}

/// A request for changes.
fn asks(d: &Decision) -> bool {
    d.verdict == Verdict::Changes && !d.merged
}

/// A request that new commits can't have answered, because nobody gave it to the agent.
pub fn owed(d: &Decision, got: Got) -> bool {
    asks(d) && got == Got::No
}

#[cfg(test)]
mod tests {
    use super::*;

    const YES: bool = true;
    const NO: bool = false;

    fn asked(revision: u32) -> Decision {
        Decision { revision, verdict: Verdict::Changes, requests: vec!["Bigger".into()], head: Some("abc".into()), repo: None, merged: false, only: Vec::new() }
    }

    fn known(revision: u32, head: &str, got: Got) -> Known {
        Known { revision, head: Ok(Some(head.into())), ended: false, got, since: None }
    }

    /// For the person, for `reply`, and whether `add` has to wait for it to be read.
    fn says(k: &Known, d: &Decision) -> (bool, bool, bool) {
        (k.counts(d), k.gives(d), k.missing(d))
    }

    /// Every way a request can meet a push: with and without evidence, read or not, open or not.
    #[test]
    fn a_request_counts_until_it_is_answered_and_reaches_the_agent() {
        // Evidence, pushed, whether the agent has it, and what is said while it is open.
        let table = [
            (NO, NO, Got::No, (YES, YES, YES)),
            (NO, NO, Got::Perhaps, (YES, YES, YES)),
            (NO, NO, Got::Yes, (YES, YES, NO)),
            (NO, YES, Got::No, (YES, YES, YES)),
            (NO, YES, Got::Perhaps, (NO, NO, NO)),
            (NO, YES, Got::Yes, (NO, NO, NO)),
            (YES, NO, Got::No, (YES, YES, YES)),
            (YES, NO, Got::Perhaps, (YES, YES, YES)),
            (YES, NO, Got::Yes, (YES, YES, NO)),
            (YES, YES, Got::No, (YES, YES, YES)),
            // The two questions differ: the person looks again, and `reply` still has it.
            (YES, YES, Got::Perhaps, (NO, YES, YES)),
            (YES, YES, Got::Yes, (NO, YES, NO)),
        ];
        for (evidence, pushed, got, open) in table {
            let d = asked(evidence.into());
            let mut k = known(evidence.into(), if pushed { "abc1" } else { "abc" }, got);
            assert_eq!(says(&k, &d), open, "evidence {evidence}, pushed {pushed}, {got:?}");
            // Merged or closed, nobody has to do anything.
            k.ended = true;
            assert_eq!(says(&k, &d), (NO, NO, NO), "ended, evidence {evidence}, pushed {pushed}, {got:?}");
        }
    }

    /// Asked at "abc", and the agent got it when the pull request was at "abc1".
    #[test]
    fn a_push_from_before_the_agent_got_it_is_not_its_answer() {
        for evidence in [false, true] {
            let d = asked(evidence.into());
            let at = |head| Known { since: Some("abc1".into()), ..known(evidence.into(), head, Got::Yes) };
            assert_eq!(says(&at("abc1"), &d), (YES, YES, NO), "evidence {evidence}");
            // A later push is, and without evidence `reply` has nothing more to give.
            assert_eq!(says(&at("abc2"), &d), (NO, evidence, NO), "evidence {evidence}");
            // Back where the person looked, nothing answered it.
            assert_eq!(says(&at("abc"), &d), (YES, YES, NO), "evidence {evidence}");
            // Only what the agent is known to have got: a copy by hand is answered by any push.
            let copied = Known { got: Got::Perhaps, ..at("abc1") };
            assert_eq!(says(&copied, &d), (NO, evidence, evidence), "evidence {evidence}");
        }
    }

    #[test]
    fn a_list_that_cannot_tell_answers_nothing_and_one_that_lacks_it_does() {
        for revision in [0, 1] {
            let d = asked(revision);
            for got in [Got::No, Got::Perhaps, Got::Yes] {
                let k = Known { head: Err(()), ..known(revision, "", got) };
                assert_eq!((k.counts(&d), k.gives(&d)), (YES, YES), "{revision} {got:?}");
                // Gone from the list, and nobody wrote down yet how it ended.
                let k = Known { head: Ok(None), ..k };
                assert_eq!((k.counts(&d), k.gives(&d)), (NO, revision > 0), "{revision} {got:?}");
                // Asked with no commit in view: nobody can tell that there are new ones.
                let bare = Decision { head: None, ..d.clone() };
                assert!(k.counts(&bare) && k.gives(&bare), "{revision} {got:?}");
            }
        }
    }

    /// Somebody else's pull request leaves the list once it is approved, and that is no new commit.
    #[test]
    fn an_approval_without_evidence_is_still_given_when_the_list_lacks_it() {
        let d = Decision { verdict: Verdict::Approved, requests: Vec::new(), ..asked(0) };
        let gone = Known { head: Ok(None), ..known(0, "", Got::No) };
        assert_eq!(says(&gone, &d), (YES, YES, NO));
        // Once it is known to be merged or closed, `reply` says that instead.
        assert_eq!(says(&Known { ended: true, ..gone }, &d), (YES, NO, NO));
    }

    #[test]
    fn an_answer_to_another_revision_no_longer_counts() {
        for merged in [false, true] {
            let d = Decision { merged, ..asked(1) };
            assert_eq!(says(&known(2, "abc", Got::No), &d), (NO, NO, NO));
        }
    }

    #[test]
    fn an_approval_is_given_but_is_never_a_request() {
        // Evidence, pushed, closed, and whether `reply` gives it.
        let table = [(NO, NO, NO, YES), (NO, YES, NO, NO), (NO, NO, YES, NO), (YES, NO, NO, YES), (YES, YES, NO, YES), (YES, NO, YES, YES)];
        for (evidence, pushed, ended, gives) in table {
            let d = Decision { verdict: Verdict::Approved, requests: Vec::new(), ..asked(evidence.into()) };
            let k = Known { ended, ..known(evidence.into(), if pushed { "abc1" } else { "abc" }, Got::No) };
            let case = format!("evidence {evidence}, pushed {pushed}, ended {ended}");
            // On your own it stands, whatever happens to it later.
            assert_eq!(says(&k, &d), (YES, gives, NO), "{case}");
            // On somebody else's, new commits take the approval away for both the person and `reply`.
            let theirs = Known { got: Got::OnGitHub, ..k.clone() };
            assert_eq!(says(&theirs, &d), (!pushed, gives && !pushed, NO), "{case}");
            // One merged from here is given whatever the list says, and gets no more commits: with
            // others it is a different pull request.
            let merged = Decision { merged: true, ..d };
            assert_eq!(says(&k, &merged), (!pushed, YES, NO), "{case}");
            assert_eq!(says(&theirs, &merged), (!pushed, YES, NO), "{case}");
        }
    }

    #[test]
    fn a_push_answers_what_was_asked_on_somebody_elses() {
        // Evidence, pushed, for the person and for `reply`.
        for (evidence, pushed, counts, gives) in [(NO, NO, YES, YES), (NO, YES, NO, NO), (YES, NO, YES, YES), (YES, YES, NO, YES)] {
            let d = asked(evidence.into());
            let k = known(evidence.into(), if pushed { "abc1" } else { "abc" }, Got::OnGitHub);
            assert_eq!(says(&k, &d), (counts, gives, NO), "evidence {evidence}, pushed {pushed}");
        }
    }

    #[test]
    fn an_approval_stays_when_the_list_cannot_tell() {
        for got in [Got::No, Got::OnGitHub] {
            for merged in [false, true] {
                let d = Decision { verdict: Verdict::Approved, requests: Vec::new(), merged, ..asked(1) };
                for head in [Err(()), Ok(None)] {
                    let k = Known { head, ..known(1, "", got) };
                    assert_eq!((k.counts(&d), k.gives(&d)), (YES, YES), "{got:?}, merged {merged}");
                }
                // Given with no commit in view: nobody can tell that there are new ones.
                let bare = Decision { head: None, ..d };
                let k = known(1, "abc1", got);
                assert_eq!((k.counts(&bare), k.gives(&bare)), (YES, YES), "{got:?}, merged {merged}");
                // Without evidence either, an unreadable list takes nothing away.
                let plain = Decision { revision: 0, verdict: Verdict::Approved, requests: Vec::new(), merged, ..asked(0) };
                let unknown = Known { head: Err(()), ..known(0, "", got) };
                assert_eq!((unknown.counts(&plain), unknown.gives(&plain)), (YES, YES), "rev 0 {got:?}, merged {merged}");
            }
        }
    }
}
