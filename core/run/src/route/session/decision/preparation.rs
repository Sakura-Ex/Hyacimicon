//! 备战命令复用角色、商店和装备入口。动作结束后由决策会话统一结清商店奖励。
use super::{Action, ActionError, ActionResult, MatchSession};

impl MatchSession {
    pub(super) fn prepare(
        &mut self,
        action: Action<'_>,
        below: crate::effect::Draw<'_>,
    ) -> Result<ActionResult, ActionError> {
        use Action::*;
        use ActionError as E;
        let run = &mut self.run;
        match action {
            Buy(i) => {
                run.buy_with_companion(i, below).map_err(E::Purchase)?;
            }
            UseGardenItem { item, target } => {
                if !run.use_garden_item(item, target) {
                    return Err(E::CannotUseGardenItem);
                }
            }
            OpenTrailblaze => {
                if run
                    .traits
                    .trailblaze_shop()
                    .is_some_and(|shop| shop.is_open())
                    || !run.show_trailblaze_shop(below)
                {
                    return Err(E::CannotTradeTrailblaze);
                }
            }
            BuyTrailblaze(i) => {
                if !run.buy_trailblaze_offer_with(i, below) {
                    return Err(E::CannotTradeTrailblaze);
                }
            }
            CloseTrailblaze => {
                if !run
                    .traits
                    .trailblaze_shop()
                    .is_some_and(|shop| shop.is_open())
                {
                    return Err(E::CannotTradeTrailblaze);
                }
                run.traits.close_trailblaze_shop();
            }
            BuyJade(sku) => {
                if !run.buy_jade(sku, below) {
                    return Err(E::CannotTradeJade);
                }
            }
            RefreshJade => {
                if !run.refresh_jade(below) {
                    return Err(E::CannotTradeJade);
                }
            }
            BuyAha => {
                run.buy_aha_offer(below).map_err(E::Purchase)?;
            }
            EquipAha(id) => {
                if !run.equip_aha(id) {
                    return Err(E::CannotEquip);
                }
            }
            EquipAhaOnCharacter { instance, unit } => {
                if !run.equip_aha_on_character(instance, unit) {
                    return Err(E::CannotEquip);
                }
            }
            UseAhaWrench(id) => {
                if !run.use_aha_removal_wrench(id) {
                    return Err(E::CannotUseWrench);
                }
            }
            UseAhaPrivilege { card, target } => {
                if !run.use_aha_privilege_card(card, target) {
                    return Err(E::CannotUseAhaPrivilege);
                }
            }
            ViewAhaFurnace { furnace, target } => {
                return run
                    .view_aha_furnace(furnace, target, below)
                    .map(ActionResult::Equipment)
                    .ok_or(E::CannotUseFurnace);
            }
            UseAhaFurnace {
                furnace,
                target,
                choice,
            } => {
                if !run.use_aha_furnace(furnace, target, choice) {
                    return Err(E::CannotUseFurnace);
                }
            }
            BuyXp => {
                run.buy_shop_xp().map_err(E::BuyXp)?;
            }
            RefreshShop => run.buy_shop_refresh(below).map_err(E::Purchase)?,
            LockShop(locked) => run.set_shop_locked(locked),
            UseWrench(unit) => {
                if !run.use_wrench(unit) {
                    return Err(E::CannotUseWrench);
                }
            }
            UseFurnace(target) => {
                if !run.use_furnace(target, below) {
                    return Err(E::CannotUseFurnace);
                }
            }
            UseProjector { kind, target } => {
                if !run.use_projector(kind, target) {
                    return Err(E::CannotUseProjector);
                }
            }
            SellEquipment(instance) => {
                run.sell_equipment(instance).ok_or(E::CannotSellEquipment)?;
            }
            Sell(id) => {
                if !run.can_sell_unit(id) {
                    return Err(E::InvalidUnit);
                }
                run.sell_unit(id);
            }
            CombineInBag(first, second) => {
                if !run.combine_in_bag(first, second) {
                    return Err(E::CannotCombine);
                }
            }
            Equip { instance, unit } => {
                if !run.equip_from_bag(instance, unit) {
                    return Err(E::CannotEquip);
                }
            }
            ViewBox(pos) => {
                if let Some(options) = run.view_hiring(pos, &mut *below) {
                    return Ok(ActionResult::Hiring(options));
                }
                return run
                    .view_equipment_box(pos, below)
                    .map(ActionResult::Equipment)
                    .ok_or(E::CannotOpen);
            }
            ChooseBox(pos, choice) => {
                if run.hire_character(pos, choice).is_none()
                    && run.open_equipment_box(pos, choice).is_none()
                    && run.open_aha_equipment_box(pos, choice).is_none()
                {
                    return Err(E::InvalidChoice);
                }
            }
            ChooseMentor { student, mentor } => {
                if !run.choose_mentor(student, mentor) {
                    return Err(E::InvalidChoice);
                }
            }
            UsePrivilege { card, instance } => {
                if !run.use_privilege_card(card, instance) {
                    return Err(E::CannotUsePrivilege);
                }
            }
            SacrificeToPhainon { owner, source } => {
                run.sacrifice_to_phainon(owner, source)
                    .ok_or(E::InvalidChoice)?;
            }
            ChooseDancePartners { first, second } => {
                if !run.choose_trait_units(crate::traits::DANCE, [first, second]) {
                    return Err(E::InvalidChoice);
                }
            }
            ChooseRanger { target } => {
                if !run.choose_trait_units(crate::traits::RANGER, [target]) {
                    return Err(E::InvalidChoice);
                }
            }
            ChooseImbibitorTrait(id) => {
                if !run.choose_imbibitor_trait(id) {
                    return Err(E::InvalidChoice);
                }
            }
            Wait(ms) => {
                self.advance_preparation_time(ms, below).map_err(E::Route)?;
            }
            _ => return Err(E::UnexpectedAction),
        }
        Ok(ActionResult::Applied)
    }
}
