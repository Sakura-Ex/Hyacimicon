//! 一次摘下同一持有者的选定实例和已失效的共享镜像，移除原因决定所属批次。
use super::*;
use crate::engine::{effects::Removal, resolution_batch::BatchEntries};

impl Removal<'_> {
    /// 替换或转移中的局部摘除留待新件安装。独立轴沿用自己的时钟和通知。
    pub(in crate::engine) fn updates_unit(self, summon: Option<SummonId>) -> bool {
        !matches!(self, Self::Local(_)) && summon.is_none()
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 只修改状态簿和本批待刷新名单。逐目标与整组保护沿用各自的通知时点。
    pub(in crate::engine) fn detach_statuses(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        summon: Option<SummonId>,
        removal: Removal<'_>,
        report: bool,
        batch: &mut StatusBatch,
    ) -> (usize, Removals) {
        let update_unit = removal.updates_unit(summon);
        // 前一名持有者的移除回调可能刚召出忆灵，本轮要连同新接收的共享镜像一起撤下。
        let links = update_unit && self.has_status_links();
        let record_ids = report || links;
        #[cfg(feature = "diagnostics")]
        let record_ids = record_ids || self.trace;
        let mut group = Removals::new(recipient);
        let mut record = |m: &ModifierInstance<'_>| group.record(m, record_ids);
        let (removed, tracks_hp) = match removal {
            Removal::Local(reference)
            | Removal::Expired(reference)
            | Removal::Consumed(reference) => {
                reference.remove_from(self, recipient, summon, record)
            }
            Removal::Dispelled(references) => {
                let mut count = 0;
                let mut hp = false;
                for reference in references {
                    let (n, tracks_hp) =
                        reference.remove_from(self, recipient, summon, &mut record);
                    count += n;
                    hp |= tracks_hp;
                }
                (count, hp)
            }
            Removal::BySource(key, source) => self
                .effect_modifiers(recipient, summon)
                .remove(key, source, record),
            Removal::Protection(key) => {
                self.effect_modifiers(recipient, summon)
                    .remove(key, Some(actor), record)
            }
            Removal::OnDelay => self
                .effect_modifiers(recipient, summon)
                .remove_on_delay(record),
            Removal::Dots => self.effect_modifiers(recipient, summon).remove_dots(record),
        };
        if removed > 0 && links {
            for key in group.changed_keys() {
                self.update_shared_links(recipient, key, &[], &mut batch.hp);
            }
        }
        if update_unit && tracks_hp {
            batch.hp.record_once(recipient);
        }
        (removed, group)
    }
}
