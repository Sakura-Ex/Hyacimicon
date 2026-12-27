//! 组装时绑定的状态身份及持有者属性。
/// 返回状态身份和持有者的属性变化，供安装时组装修饰器定义。
pub(super) fn attack(
    params: &super::generated_skills::Params,
) -> (
    crate::content::prelude::ModifierKey,
    crate::modifiers::PropertyChange,
) {
    use crate::modifiers::Property;

    (
        super::generated_keys::ATTACK,
        crate::content::characters::support::change(Property::AttackAddedRatio, params.attack),
    )
}
