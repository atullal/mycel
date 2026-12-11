//! Stable member references using ordinary message text understood by older clients.
use super::*;

const DEST: &str = "](mycel:member:";

pub(super) fn display(body: &str) -> (Option<String>, Vec<String>) {
    if !body.contains("@[") {
        return (None, Vec::new());
    }
    let mut rest = body;
    let mut output = String::new();
    let mut peers = Vec::new();
    while let Some((prefix, after)) = rest.split_once("@[") {
        output.push_str(prefix);
        let matched = after.as_bytes().windows(DEST.len()).take(257).position(|w| w == DEST.as_bytes()).and_then(|i| {
            let name = &after[..i];
            if name.is_empty() || name.len() > 256 || name.contains(['[', ']', '\n', '\r']) {
                return None;
            }
            let target = &after[i + DEST.len()..];
            let id = target.get(..64)?;
            if !target.get(64..)?.starts_with(')') || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            Some((name, id.to_ascii_lowercase(), &target[65..]))
        });
        if let Some((name, id, tail)) = matched {
            output.push('@');
            output.push_str(name);
            if !peers.contains(&id) {
                peers.push(id);
            }
            rest = tail;
        } else {
            output.push_str("@[");
            rest = after;
        }
    }
    if peers.is_empty() {
        return (None, peers);
    }
    output.push_str(rest);
    (Some(output), peers)
}

impl Runtime {
    pub fn mention_text(&self, id: String, member: String) -> Result<String> {
        let conversation = self.conversation(id)?;
        let person = conversation
            .members
            .iter()
            .find(|m| m.id == member && !m.is_me && m.role != MemberRole::Keeper)
            .context("Choose a participant in this conversation")?;
        let name: String =
            person.name.chars().filter(|c| !c.is_control() && !matches!(c, '[' | ']')).take(64).collect();
        let name = if name.trim().is_empty() { "Member" } else { name.trim() };
        Ok(format!("@[{name}](mycel:member:{})", person.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mentions_render_names_without_confusing_duplicate_display_names() {
        let a = "ab".repeat(32);
        let b = "cd".repeat(32);
        let text = format!("Hey @[Sam](mycel:member:{a}) and @[Sam](mycel:member:{b})");
        assert_eq!(display(&text), (Some("Hey @Sam and @Sam".into()), vec![a, b]));
        assert_eq!(display("plain @[Sam](https://example.org)"), (None, vec![]));
    }
}
