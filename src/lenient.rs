//! Reading workspace.json without failing on what this version doesn't know: a value written
//! by another (often newer) Orchestra, such as a new step status, a new AI or a new kind of
//! column. Fields this version doesn't know are already ignored by serde (no struct denies
//! them); these helpers do the same for values. A field whose value can't be read takes its
//! default, and an item of a list or a map that can't be read is left out, instead of making
//! the whole file unreadable. What is ignored is lost at the next save, like an unknown field.
//!
//! Used with `#[serde(default, deserialize_with = "crate::lenient::…")]`: `default` covers the
//! field being absent, the helper covers it being there with a value this version can't read.
//! workspace.json is the only format these types are read from: the helpers go through a
//! `serde_json::Value`, which needs a self-describing format.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Says on the error output what was left out or replaced, cut to a readable length.
fn left_out(what: &str, e: &serde_json::Error, v: &Value) {
    let mut shown = v.to_string();
    if shown.len() > 200 {
        let mut end = 200;
        while !shown.is_char_boundary(end) {
            end -= 1;
        }
        shown.truncate(end);
        shown.push('…');
    }
    eprintln!("orchestra: {what}, unreadable by this version ({e}): {shown}");
}

/// The field's value, or its default when this version can't read it (an enum's variant it
/// doesn't know, for instance: a step status or an AI added by a newer version).
pub fn or_default<'de, D, T>(de: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let v = Value::deserialize(de)?;
    Ok(T::deserialize(&v).unwrap_or_else(|e| {
        left_out("value replaced by its default", &e, &v);
        T::default()
    }))
}

/// The items of a list, leaving out the ones this version can't read. A value that isn't a
/// list at all reads as an empty one.
pub fn vec<'de, D, T>(de: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = match Value::deserialize(de)? {
        Value::Array(items) => items,
        Value::Null => return Ok(Vec::new()),
        other => {
            eprintln!("orchestra: list left empty, not a list: {other}");
            return Ok(Vec::new());
        }
    };
    Ok(raw
        .into_iter()
        .filter_map(|v| match T::deserialize(&v) {
            Ok(item) => Some(item),
            Err(e) => {
                left_out("item left out", &e, &v);
                None
            }
        })
        .collect())
}

/// The entries of a map keyed by name or id, leaving out the ones whose value this version
/// can't read. A value that isn't a map at all reads as an empty one.
pub fn map<'de, D, T>(de: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = match Value::deserialize(de)? {
        Value::Object(entries) => entries,
        Value::Null => return Ok(BTreeMap::new()),
        other => {
            eprintln!("orchestra: map left empty, not a map: {other}");
            return Ok(BTreeMap::new());
        }
    };
    Ok(raw
        .into_iter()
        .filter_map(|(k, v)| match T::deserialize(&v) {
            Ok(item) => Some((k, item)),
            Err(e) => {
                left_out("entry left out", &e, &v);
                None
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::Deserialize;

    #[derive(Debug, Default, PartialEq, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Color {
        #[default]
        Red,
        Blue,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    struct Item {
        name: String,
        #[serde(default, deserialize_with = "super::or_default")]
        color: Color,
    }

    #[derive(Debug, Deserialize)]
    struct Holder {
        #[serde(default, deserialize_with = "super::or_default")]
        color: Color,
        #[serde(default, deserialize_with = "super::or_default")]
        maybe: Option<Color>,
        #[serde(default, deserialize_with = "super::vec")]
        items: Vec<Item>,
        #[serde(default, deserialize_with = "super::map")]
        named: BTreeMap<String, Item>,
    }

    #[test]
    fn unknown_values_take_their_default_and_unreadable_items_are_left_out() {
        let h: Holder = serde_json::from_str(
            r#"{"color": "green", "maybe": "purple", "unknown_field": [1, 2],
                "items": [{"name": "a", "color": "blue"}, {"color": "blue"},
                          {"name": "c", "color": "teal"}, 7],
                "named": {"x": {"name": "x"}, "y": {"name": 3}}}"#,
        )
        .unwrap();
        assert_eq!(h.color, Color::Red);
        assert_eq!(h.maybe, None);
        let names: Vec<_> = h.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["a", "c"]);
        assert_eq!(h.items[0].color, Color::Blue);
        assert_eq!(h.items[1].color, Color::Red);
        assert_eq!(h.named.keys().collect::<Vec<_>>(), ["x"]);
    }

    #[test]
    fn known_values_absent_fields_and_wrong_shapes() {
        let h: Holder = serde_json::from_str(r#"{"color": "blue", "maybe": "blue"}"#).unwrap();
        assert_eq!(h.color, Color::Blue);
        assert_eq!(h.maybe, Some(Color::Blue));
        assert!(h.items.is_empty() && h.named.is_empty());
        let h: Holder =
            serde_json::from_str(r#"{"maybe": null, "items": "no", "named": [1]}"#).unwrap();
        assert_eq!(h.maybe, None);
        assert!(h.items.is_empty() && h.named.is_empty());
    }
}
