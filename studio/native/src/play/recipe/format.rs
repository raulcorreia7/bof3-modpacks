use super::*;
use serde::Serialize;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::play) struct Artwork {
    pub(super) version: u8,
    pub(super) edition: String,
    pub(super) profile: String,
    #[serde(default)]
    pub(in crate::play) groups: Vec<String>,
    #[serde(default, deserialize_with = "unique_fields")]
    pub(in crate::play) mix: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) addons: Vec<String>,
    #[serde(default, deserialize_with = "unique_fields")]
    pub(in crate::play) textures: BTreeMap<String, String>,
    #[serde(
        default,
        deserialize_with = "unique_media",
        skip_serializing_if = "media::Portable::is_empty"
    )]
    pub(super) media: media::Portable,
}

// A map normally keeps the last value for a repeated key. The subset builder
// rejects ambiguous recipes, so refuse them before replacing the current mix.
fn unique_fields<'de, D, V>(input: D) -> Result<BTreeMap<String, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    struct Fields<V>(std::marker::PhantomData<V>);
    impl<'de, V: Deserialize<'de>> serde::de::Visitor<'de> for Fields<V> {
        type Value = BTreeMap<String, V>;

        fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
            out.write_str("distinct recipe choices")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut fields = BTreeMap::new();
            while let Some((key, value)) = map.next_entry()? {
                if fields.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("Duplicate recipe choice"));
                }
            }
            Ok(fields)
        }
    }
    input.deserialize_map(Fields(std::marker::PhantomData))
}

fn unique_media<'de, D: serde::Deserializer<'de>>(input: D) -> Result<media::Portable, D::Error> {
    let fields = unique_fields(input)?;
    Ok(fields.into_iter().collect())
}

pub(super) fn option(choices: Options, value: &str) -> Result<&'static str, String> {
    choices
        .iter()
        .find(|row| row.0 == value)
        .map(|row| row.0)
        .ok_or_else(|| "Unsupported display setting".into())
}
