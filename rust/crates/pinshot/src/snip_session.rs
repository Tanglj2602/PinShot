//! UI-independent ownership and transition rules for one screenshot session.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SessionId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    Preparing,
    Capturing,
    Selecting,
    Editing,
    Outputting,
}

use Phase::*;

#[derive(Debug)]
pub(crate) struct Session {
    phase: Phase,
    serial: u64,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            phase: Idle,
            serial: 0,
        }
    }
}

impl Session {
    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }

    pub(crate) fn id(&self) -> Option<SessionId> {
        (self.phase != Idle).then_some(SessionId(self.serial))
    }

    pub(crate) fn arm(&mut self) -> Option<SessionId> {
        if self.phase != Idle {
            return None;
        }
        self.serial = self.serial.checked_add(1)?;
        self.phase = Preparing;
        self.id()
    }

    pub(crate) fn transition(&mut self, id: SessionId, to: Phase) -> bool {
        if self.id() != Some(id)
            || !matches!(
                (self.phase, to),
                (Preparing, Capturing)
                    | (Capturing, Selecting)
                    | (Selecting, Editing)
                    | (Editing, Selecting)
                    | (Selecting | Editing, Outputting)
                    | (Outputting, Selecting | Editing)
            )
        {
            return false;
        }
        self.phase = to;
        true
    }

    pub(crate) fn finish(&mut self, id: SessionId) -> bool {
        if self.id() != Some(id) {
            return false;
        }
        self.phase = Idle;
        true
    }

    pub(crate) fn has_overlay(&self) -> bool {
        matches!(self.phase, Selecting | Editing | Outputting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_trigger_cannot_arm_during_any_active_phase() {
        let mut s = Session::default();
        let id = s.arm().unwrap();
        for phase in [Capturing, Selecting, Editing, Outputting] {
            assert!(s.arm().is_none());
            assert!(s.transition(id, phase));
        }
        assert!(s.arm().is_none());
        assert!(s.finish(id));
        assert_ne!(s.arm(), Some(id));
    }

    #[test]
    fn timeout_discards_late_completion_even_after_rearming() {
        let mut s = Session::default();
        let stale = s.arm().unwrap();
        assert!(s.transition(stale, Capturing));
        assert!(s.finish(stale));
        let current = s.arm().unwrap();
        assert!(s.transition(current, Capturing));
        assert!(!s.transition(stale, Selecting));
        assert!(!s.finish(stale));
        assert!(s.transition(current, Selecting));
    }

    #[test]
    fn output_failure_preserves_editor_and_allows_retry() {
        let mut s = Session::default();
        let id = s.arm().unwrap();
        assert!(!s.transition(id, Outputting));
        assert!(s.transition(id, Capturing));
        assert!(s.transition(id, Selecting));
        assert!(s.transition(id, Editing));
        for _ in 0..100 {
            assert!(s.transition(id, Outputting));
            assert!(s.transition(id, Editing));
        }
        assert!(s.finish(id));
        assert!(!s.has_overlay());
    }

    #[test]
    fn capture_or_window_failure_releases_session() {
        let mut s = Session::default();
        for _ in 0..100 {
            let id = s.arm().unwrap();
            assert!(s.transition(id, Capturing));
            assert!(s.finish(id));
            assert_eq!(s.phase(), Idle);
        }
    }
}
