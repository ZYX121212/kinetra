//! Finite original-call deduplication for one local task; no authority or resume.
use super::{AutonomousSim, OwnerError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Call {
    pub(super) task: u128,
    pub(super) session: u128,
    pub(super) response: String,
    pub(super) provider_tool_id: String,
    pub(super) entity: kinetra_core::WorldEntityId,
    pub(super) context: u64,
    pub(super) invocation: u128,
    skill: u128,
    revision: u64,
    scene: u64,
    state: u64,
}
impl Call {
    pub(super) fn parse(fields: &[&str]) -> Result<Self, OwnerError> {
        let [
            task,
            session,
            response,
            call,
            entity,
            context,
            invocation,
            skill,
            revision,
            scene,
            state,
        ] = fields
        else {
            return Err(OwnerError::Scope);
        };
        Ok(Self {
            task: id(task)?,
            session: id(session)?,
            response: provider_id(response)?,
            provider_tool_id: provider_id(call)?,
            entity: kinetra_core::WorldEntityId::from_u128(id(entity)?),
            context: number(context)?,
            invocation: id(invocation)?,
            skill: id(skill)?,
            revision: number(revision)?,
            scene: number(scene)?,
            state: number(state)?,
        })
    }
    pub(super) fn require_scope(&self, owner: &AutonomousSim) -> Result<(), OwnerError> {
        let identity = owner.task.declaration().identity();
        if self.task != identity.id().as_u128() || self.session != identity.session().as_u128() {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    pub(super) fn require_current(&self, owner: &AutonomousSim) -> Result<(), OwnerError> {
        self.require_scope(owner)?;
        if self.skill != owner.descriptor.skill_id().as_u128()
            || self.revision != owner.descriptor.revision().get()
            || self.scene != owner.world_version
            || self.context != owner.world_version
            || self.state != owner.state_version
        {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    pub(super) fn original(&self) -> String {
        format!(
            "invoke-once {:032x} {:032x} {} {} {:032x} {} {:032x} {:032x} {} {} {}",
            self.task,
            self.session,
            hex(&self.response),
            hex(&self.provider_tool_id),
            self.entity.as_u128(),
            self.context,
            self.invocation,
            self.skill,
            self.revision,
            self.scene,
            self.state
        )
    }
    fn same_key(&self, other: &Self) -> bool {
        self.task == other.task
            && self.session == other.session
            && self.response == other.response
            && self.provider_tool_id == other.provider_tool_id
    }
}
struct Entry {
    call: Call,
    result: Option<String>,
    input: u16,
}
pub(super) struct Journal {
    entries: Vec<Entry>,
}
impl Journal {
    pub(super) fn new() -> Self {
        Self {
            entries: Vec::with_capacity(24),
        }
    }
    // Exact original args are compared before any freshness/budget checks.
    pub(super) fn lookup(&self, call: &Call) -> Result<Option<&str>, OwnerError> {
        if let Some(entry) = self.entries.iter().find(|entry| entry.call.same_key(call)) {
            if entry.call != *call {
                return Err(OwnerError::Scope);
            }
            return entry.result.as_deref().map(Some).ok_or(OwnerError::Scope);
        }
        Ok(None)
    }
    #[cfg(test)]
    pub(super) fn reserve(&mut self, call: Call) -> Result<usize, OwnerError> {
        self.reserve_input(call, 0)
    }
    pub(super) fn original_input(&self, call: &Call) -> Result<Option<u16>, OwnerError> {
        self.entries
            .iter()
            .find(|entry| entry.call == *call)
            .map(|entry| Some(entry.input))
            .ok_or(OwnerError::Scope)
    }
    pub(super) fn reserve_input(&mut self, call: Call, input: u16) -> Result<usize, OwnerError> {
        if self.entries.len() == 24 || self.entries.iter().any(|entry| entry.call.same_key(&call)) {
            return Err(OwnerError::Scope);
        }
        let index = self.entries.len();
        self.entries.push(Entry {
            call,
            result: None,
            input,
        });
        Ok(index)
    }
    pub(super) fn finish(&mut self, index: usize, result: String) -> Result<(), OwnerError> {
        let entry = self.entries.get_mut(index).ok_or(OwnerError::Scope)?;
        if entry.result.is_some() || result.len() > 16384 {
            return Err(OwnerError::Scope);
        }
        entry.result = Some(result);
        Ok(())
    }
}
fn number(s: &str) -> Result<u64, OwnerError> {
    let n = s.parse().map_err(|_| OwnerError::Scope)?;
    if n == 0 {
        return Err(OwnerError::Scope);
    }
    Ok(n)
}
fn id(s: &str) -> Result<u128, OwnerError> {
    if s.len() != 32
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OwnerError::Scope);
    }
    let n = u128::from_str_radix(s, 16).map_err(|_| OwnerError::Scope)?;
    if n == 0 {
        return Err(OwnerError::Scope);
    }
    Ok(n)
}
fn provider_id(s: &str) -> Result<String, OwnerError> {
    if s.is_empty()
        || s.len() > 512
        || s.len() % 2 != 0
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OwnerError::Scope);
    }
    let bytes = (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| OwnerError::Scope))
        .collect::<Result<Vec<_>, _>>()?;
    if !bytes.iter().all(u8::is_ascii_graphic) {
        return Err(OwnerError::Scope);
    }
    String::from_utf8(bytes).map_err(|_| OwnerError::Scope)
}
fn hex(s: &str) -> String {
    s.bytes()
        .flat_map(|b| {
            let chars = b"0123456789abcdef";
            [
                char::from(chars[usize::from(b >> 4)]),
                char::from(chars[usize::from(b & 15)]),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_calls_reject_conflicting_args_pending_reuse_and_capacity_extension() {
        let fields = [
            "00000000000000000000000000000001",
            "00000000000000000000000000000002",
            "726573706f6e7365",
            "63616c6c",
            "00000000000000000000000000000004",
            "1",
            "00000000000000000000000000000005",
            "00000000000000000000000000000006",
            "1",
            "1",
            "2",
        ];
        let call = Call::parse(&fields).expect("original");
        assert_eq!(
            Call::parse(
                &call
                    .original()
                    .split_ascii_whitespace()
                    .skip(1)
                    .collect::<Vec<_>>()
            )
            .expect("canonical"),
            call
        );
        let mut journal = Journal::new();
        let index = journal
            .reserve(call.clone())
            .expect("reserve before dispatch");
        assert!(journal.lookup(&call).is_err());
        journal
            .finish(index, "original physical result".into())
            .expect("commit");
        assert_eq!(
            journal.lookup(&call).expect("duplicate"),
            Some("original physical result")
        );
        for field in 0..7 {
            let mut conflict = call.clone();
            match field {
                0 => conflict.state += 1,
                1 => conflict.scene += 1,
                2 => conflict.revision += 1,
                3 => conflict.skill += 1,
                4 => conflict.invocation += 1,
                5 => conflict.entity = kinetra_core::WorldEntityId::from_u128(9),
                _ => conflict.context += 1,
            }
            assert!(
                journal.lookup(&conflict).is_err(),
                "original argument {field}"
            );
        }
        assert!(journal.reserve(call.clone()).is_err());
        for n in 1..24 {
            let mut next = call.clone();
            next.response = format!("response_{n}");
            journal.reserve(next).expect("bounded original slot");
        }
        let mut excess = call;
        excess.response = "excess".into();
        assert!(journal.reserve(excess).is_err());
        for value in ["", "00", "0a", "7f", "Ff", "f", &"61".repeat(257)] {
            assert!(provider_id(value).is_err());
        }
        assert_eq!(
            provider_id(&"61".repeat(256)).expect("boundary"),
            "a".repeat(256)
        );
    }
}
