//! 4.8 GridFightAffixConfig.ID。开局触发和后续操作读取不同阶段的有效列表。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AffixId(pub(crate) u32);

pub(crate) const GROWING_PAINS: AffixId = AffixId(4018);
pub(crate) const CRAFT_WASTE: AffixId = AffixId(4019);
pub(crate) const BAD_START: AffixId = AffixId(4020);
pub(crate) const RUST: AffixId = AffixId(4026);
pub(crate) const SQUAD_ASSASSIN: AffixId = AffixId(4035);
pub(crate) const MALICIOUS_FURY: AffixId = AffixId(4036);
pub(crate) const FINANCING_CRISIS: AffixId = AffixId(4039);
pub(crate) const SHORTAGE: AffixId = AffixId(4040);
