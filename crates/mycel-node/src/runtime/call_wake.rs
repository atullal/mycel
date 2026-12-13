//! Recipient-sealed, short-lived notice of an actual outgoing call.
//! Granting access, answering and carrying media still require the call protocol.
use super::*;
use data_encoding::BASE64URL_NOPAD;
use mycel_crypto::{Lockbox, Sig, seal_lockbox};

const CONTEXT: &str = "mycel/v1/voip-invitation";
const LIFETIME_MS: u64 = 45_000;
const STATE: &str = "native-answered-wake-hints";

#[derive(Serialize, Deserialize)]
struct Invitation {
    sender: SignPk,
    recipient: SignPk,
    space: SpaceId,
    call: Hash32,
    expires: u64,
    video: bool,
}

impl Runtime {
    pub fn outgoing_call_notices(&self, id: &str, video: bool) -> Result<Vec<(String, String)>> {
        let call = self
            .calls
            .status()
            .into_iter()
            .find(|c| {
                c.id == id
                    && c.direction == CallDirection::Outgoing
                    && matches!(c.state, CallPhase::Ringing | CallPhase::Connecting)
            })
            .context("Call is no longer ringing")?;
        let space = parse_space(&call.conversation)?;
        let call = parse_hash(&call.id)?;
        let members = self.node.with_space(&space, |r| r.members())?;
        let mut notices = Vec::new();
        for (member, role) in members {
            if role == Role::Relay || member.sign_pk == self.keys.sign_pk() || !self.may_call(&space, &member.sign_pk) {
                continue;
            }
            let invitation = Invitation {
                sender: self.keys.sign_pk(),
                recipient: member.sign_pk,
                space,
                call,
                expires: now_ms().saturating_add(LIFETIME_MS),
                video,
            };
            let bytes = postcard::to_allocvec(&invitation)?;
            let signed = (invitation, self.keys.sign(CONTEXT, &[&bytes]));
            let sealed = seal_lockbox(&member.kex_pk, CONTEXT.as_bytes(), &postcard::to_allocvec(&signed)?)?;
            notices.push((hex_id(&member.sign_pk), BASE64URL_NOPAD.encode(&postcard::to_allocvec(&sealed)?)));
        }
        Ok(notices)
    }

    pub fn open_call_notice(&self, encoded: &str) -> Result<serde_json::Value> {
        anyhow::ensure!(encoded.len() <= 3500, "Invalid call notice");
        let wire = BASE64URL_NOPAD.decode(encoded.as_bytes()).context("Invalid call notice")?;
        let (lockbox, end): (Lockbox, _) = postcard::take_from_bytes(&wire)?;
        anyhow::ensure!(end.is_empty(), "Invalid call notice");
        let clear = self.keys.open_lockbox(CONTEXT.as_bytes(), &lockbox)?;
        let ((invite, sig), end): ((Invitation, Sig), _) = postcard::take_from_bytes(&clear)?;
        let now = now_ms();
        anyhow::ensure!(
            end.is_empty()
                && invite.recipient == self.keys.sign_pk()
                && invite.sender != self.keys.sign_pk()
                && invite.expires > now
                && invite.expires <= now.saturating_add(LIFETIME_MS + 15_000),
            "Expired or misaddressed call"
        );
        invite.sender.verify(CONTEXT, &[&postcard::to_allocvec(&invite)?], &sig)?;
        anyhow::ensure!(
            !self.arriving.lock().contains(&invite.space) && self.may_call(&invite.space, &invite.sender),
            "This caller is unavailable"
        );
        let chat = self.conversation(invite.space.to_string())?;
        let _guard = self.call_wake_receipts.lock();
        let mut seen: BTreeMap<Hash32, u64> = self.store.kv_decode(STATE)?.unwrap_or_default();
        seen.retain(|_, expires| *expires > now);
        let duplicate = seen.contains_key(&invite.call);
        if !duplicate {
            anyhow::ensure!(seen.len() < 128, "Too many recent calls");
            seen.insert(invite.call, invite.expires);
            self.store.kv_batch_durable(vec![(STATE.into(), Some(postcard::to_allocvec(&seen)?))])?;
        }
        Ok(serde_json::json!({"call":invite.call.to_string(),"conversation":chat.id,"peer":hex_id(&invite.sender),
            "title":chat.title,"video":invite.video,"expiresAt":invite.expires,"duplicate":duplicate}))
    }
}
