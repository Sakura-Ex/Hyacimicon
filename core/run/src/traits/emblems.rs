//! 同一穿戴者每种星徽只计一人。固有、额外或百相共吟已提供同一羁绊时，沿用原来源。
use super::update_count;
use crate::{EquipmentLocation, RunState, TraitId, Unit};

// 仅用于下列 21 个已核对的星徽。物品编号减去此前缀即为 S2 羁绊编号。
pub(crate) const EMBLEM_OFFSET: u32 = 355_000_000;

impl RunState {
    pub(crate) fn has_trait_without_emblem(&self, wearer: &Unit, id: TraitId) -> bool {
        self.catalog
            .get(wearer.character)
            .innate_traits
            .contains(&id)
            || self.extra_traits(wearer.character).contains(&id)
            || self
                .traits
                .imbibitor
                .is_some_and(|choice| choice.grants_to(wearer, id))
    }

    /// 一次动作完成后，按实际穿戴和站位更新人数。档位通知只保留净变化。
    pub(super) fn sync_emblems(&mut self) {
        let mut worn = std::mem::take(&mut self.traits.worn_emblems);
        for (_, id) in worn.drain(..) {
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                &self.catalog,
                id,
                false,
            );
        }
        let mut record = |holder, id| {
            if !worn.contains(&(holder, id)) {
                worn.push((holder, id));
            }
        };
        for item in self.equipment() {
            let EquipmentLocation::Equipped { unit, .. } = item.location else {
                continue;
            };
            if let Some(id) = self.emblem_trait(item.definition_id)
                && self.field().contains(&Some(unit))
                && !self.has_trait_without_emblem(self.unit(unit), id)
            {
                record(Some(self.unit(unit).character), id);
            }
        }
        for id in self.environment_emblems() {
            record(None, id);
        }
        for &(_, id) in &worn {
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                &self.catalog,
                id,
                true,
            );
        }
        self.traits.worn_emblems = worn;
    }
}

// 4.7 S2 赛季物品经装备的 EquipFuncParamList 对应角色的固有 TraitList。
// 这里只核对固有成员关系，不能据此确定实际抽取池。
pub(crate) fn emblem_members(definition: u32) -> Option<&'static [u32]> {
    Some(match definition {
        355100102 => &[121002, 121402, 121502, 121802, 122002, 122102, 122202],
        355100202 => &[140202, 140402, 140502, 140602, 140902, 141002, 141302],
        355100302 => &[131302, 150102, 150302, 150402, 150502, 150602, 150702],
        355100402 => &[110502, 110702, 120302, 122502, 130402, 131502, 140102],
        355100502 => &[100402, 121302, 122402, 131302, 151002, 604202, 800902],
        355100602 => &[111202, 131402, 150202, 150302, 151202, 151302],
        355100802 => &[100502, 131002, 150602, 150702, 800902],
        355100902 => &[120802, 121702, 130602, 140302, 141202],
        355101002 => &[130602, 130702, 130802, 132102, 141302],
        355101202 => &[140402, 140702, currency_wars_rules::PHAINON_ROLE, 141502],
        355200102 => &[111202, 122002, 122402, 130402, 130902, 140302, 150402],
        355200202 => &[100502, 110302, 110502, 121002, 121802, 130702, 141002],
        355200302 => &[100402, 122202, 130802, 131402, 140102, 140602, 150702],
        355200402 => &[121102, 121202, 121502, 131302, 140202, 140502, 141202],
        355200502 => &[121402, 122502, 131002, 131502, 131702, 132102],
        355200602 => &[120402, 140702, 140902, 141302, 141502, 151202],
        355200702 => &[
            130602, 150102, 150202, 150602, 151112, 151122, 151132, 151302,
        ],
        355200802 => &[110702, 120502, 120802, 122102, 140402],
        355200902 => &[121702, 150502, 151002, 151202, 800902],
        355201002 => &[110502, 120302, 121102, 121702, 122202, 140902],
        355201102 => &[120802, 130402, 150302],
        _ => return None,
    })
}
