//! 组装时绑定的状态身份及持有者属性。
/// 返回状态身份和持有者的属性变化，供安装时组装修饰器定义。
pub(super) fn e6() -> (
    crate::content::prelude::ModifierKey,
    crate::modifiers::PropertyChange,
) {
    use crate::mechanics::attributes::Attribute;
    use crate::modifiers::Property;
    (
        super::generated_keys::E6,
        crate::content::characters::support::change(
            Property::Bonus(Attribute::ResistancePenetration),
            0.2,
        ),
    )
}
