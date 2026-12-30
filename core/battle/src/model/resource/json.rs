//! 解析资源标签、局部编号和上限，按各自的字段约束检查输入。
use super::{ResourceMaximum, VariableId};
use serde::{
    de::{value::MapAccessDeserializer, Error, MapAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use std::fmt;

// Serde 的内部标签无参变体会跳过剩余字段。让它们和有参变体一样按封闭结构解析。
pub(super) fn no_parameters<'de, D: Deserializer<'de>>(input: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NoParameters {}

    NoParameters::deserialize(input).map(|_| ())
}

// 绑定编号还用于其他表达式。这里收紧资源的 id 对象，编号和字段摘要的类型仍由 VariableId 解析。
pub(super) fn local_id<'de, D: Deserializer<'de>>(input: D) -> Result<VariableId, D::Error> {
    struct LocalId;

    impl<'de> Visitor<'de> for LocalId {
        type Value = serde_json::Value;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a local resource id (slot number or binding with `slot` and `field`)")
        }

        fn visit_u64<E: Error>(self, slot: u64) -> Result<Self::Value, E> {
            Ok(slot.into())
        }

        fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
            #[derive(Deserialize, Serialize)]
            #[serde(deny_unknown_fields)]
            struct Binding {
                slot: serde_json::Value,
                field: serde_json::Value,
            }

            let binding = Binding::deserialize(MapAccessDeserializer::new(map))?;
            serde_json::to_value(binding).map_err(M::Error::custom)
        }
    }

    VariableId::deserialize(input.deserialize_any(LocalId)?)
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
