//! 解析资源的局部编号和上限。
use super::{ResourceMaximum, VariableId};
use serde::{
    de::{Error, MapAccess, Visitor},
    Deserialize, Deserializer,
};
use std::fmt;

pub(super) fn local_id<'de, D: Deserializer<'de>>(input: D) -> Result<VariableId, D::Error> {
    VariableId::deserialize(input)
        .map_err(|error| D::Error::custom(format_args!("invalid local resource id: {error}")))
}

// 外部标签由键名指定。直接解析和经场景对象解析时都要指出多余的键。
impl<'de> Deserialize<'de> for ResourceMaximum {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(field_identifier, rename_all = "snake_case")]
        enum Field {
            Fixed,
            Variable,
        }

        struct Maximum;

        impl<'de> Visitor<'de> for Maximum {
            type Value = ResourceMaximum;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("ResourceMaximum with exactly one field, `fixed` or `variable`")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let maximum = match map.next_key()? {
                    Some(Field::Fixed) => ResourceMaximum::Fixed(map.next_value()?),
                    Some(Field::Variable) => ResourceMaximum::Variable(map.next_value()?),
                    None => return Err(M::Error::invalid_length(0, &self)),
                };
                if map.next_key::<Field>()?.is_some() {
                    return Err(M::Error::invalid_length(2, &self));
                }
                Ok(maximum)
            }
        }

        input.deserialize_map(Maximum)
    }
}
