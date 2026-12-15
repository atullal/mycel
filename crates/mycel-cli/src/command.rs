//! Bound HTTP commands while parsing, before constructing the runtime arguments.
//! The SDK sends a flat object, with three possible string lists or one notice.
//! Command-specific types and required fields are checked by the shared dispatcher.

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

// Covers a full group and a fully escaped 16 KiB message. Files stream separately.
pub(crate) const MAX_COMMAND_BYTES: usize = 256 * 1024;
const MAX_FIELDS: usize = 16;
const MAX_FILES: usize = 10; // chat-rules MAX_ATTACHMENTS

pub(crate) fn command_args(body: &[u8]) -> Result<Value, &'static str> {
    if body.len() > MAX_COMMAND_BYTES {
        return Err("command too large");
    }
    if body.is_empty() {
        return Ok(Value::Null);
    }
    let mut json = serde_json::Deserializer::from_slice(body);
    let args = Shape::Command.deserialize(&mut json).map_err(|_| "invalid command arguments")?;
    json.end().map_err(|_| "trailing command data")?;
    Ok(args)
}

#[derive(Clone, Copy)]
enum Shape {
    Command,
    Notice,
    Scalar,
    Strings(usize),
}

impl<'de> DeserializeSeed<'de> for Shape {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, decoder: D) -> Result<Value, D::Error> {
        decoder.deserialize_any(self)
    }
}

impl Shape {
    fn scalar<E: Error>(self, value: impl Into<Value>) -> Result<Value, E> {
        match self {
            Self::Scalar => Ok(value.into()),
            _ => Err(E::custom("unexpected scalar")),
        }
    }
}

impl<'de> Visitor<'de> for Shape {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a Mycel command argument")
    }

    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<Value, E> {
        self.scalar(value)
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Value, E> {
        self.scalar(value)
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Value, E> {
        self.scalar(value)
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Value, M::Error> {
        if !matches!(self, Self::Command | Self::Notice) {
            return Err(M::Error::custom("unexpected nested object"));
        }
        let mut args = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if key.len() > 64 || args.len() >= MAX_FIELDS || args.contains_key(&key) {
                return Err(M::Error::custom("invalid or duplicate command field"));
            }
            let field = match (self, key.as_str()) {
                (Self::Command, "notice") => Self::Notice,
                (Self::Command, "members") => Self::Strings(mycel_node::trust::MAX_MEMBERS),
                (Self::Command, "attachments" | "publicAttachments") => Self::Strings(MAX_FILES),
                _ => Self::Scalar,
            };
            args.insert(key, map.next_value_seed(field)?);
        }
        Ok(Value::Object(args))
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Value, S::Error> {
        let Self::Strings(limit) = self else {
            return Err(S::Error::custom("unexpected list"));
        };
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<String>()? {
            if items.len() >= limit {
                return Err(S::Error::custom("too many entries"));
            }
            items.push(Value::String(item));
        }
        Ok(Value::Array(items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_duplicate_keys_and_unexpected_nesting() {
        for body in [
            r#"{"path":null,"p\u0061th":"other"}"#,
            r#"{"notice":{"notice":{}}}"#,
            r#"{"members":[{}]}"#,
            r#"{"body":[]}"#,
            r#"{"title":{"title":"unexpected"}}"#,
            r#"{"attachments":["a",null]}"#,
        ] {
            assert!(command_args(body.as_bytes()).is_err(), "{body}");
        }
    }

    #[test]
    fn list_limits_and_sdk_argument_shapes() {
        for (field, limit) in
            [("members", mycel_node::trust::MAX_MEMBERS), ("attachments", MAX_FILES), ("publicAttachments", MAX_FILES)]
        {
            let ok = json!({(field): vec!["a"; limit]});
            assert_eq!(command_args(ok.to_string().as_bytes()), Ok(ok));
            let large = json!({(field): vec!["a"; limit + 1]});
            assert!(command_args(large.to_string().as_bytes()).is_err());
        }
        for args in [
            json!({"notice":{"kind":"recordsSetAside","count":2}}),
            json!({"attachments":null,"publicAttachments":[],"replyTo":null}),
            json!({"relay":false,"cacheMiB":256}),
        ] {
            assert_eq!(command_args(args.to_string().as_bytes()), Ok(args));
        }
    }
}
