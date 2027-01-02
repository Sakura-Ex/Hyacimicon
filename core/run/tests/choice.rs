use RefreshTarget::{All, Slot};
use run_core::{
    Layout, RunState,
    board::{CharacterCatalog, CharacterSpec},
    choice::{ChoiceError, ChoiceState, RefreshLimit, RefreshPrice, RefreshRule, RefreshTarget},
};

fn run(coins: u32) -> RunState {
    let catalog =
        CharacterCatalog::new([1, 0, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let mut run = RunState::empty(
        Layout {
            offers: 5,
            field: 13,
            bench: 9,
        },
        catalog.into(),
    );
    run.set_coins(coins);
    run
}

#[test]
fn spotlight_charges_by_round_across_slots_and_starts_over() {
    for (discount, expected) in [
        (6, [1, 1, 1, 1, 1, 1, 2, 2, 2]),
        (8, [1, 1, 1, 1, 1, 1, 1, 1, 2]),
    ] {
        let rule = RefreshRule::single(RefreshLimit::Unlimited).priced(RefreshPrice::Tiered {
            count: discount,
            initial: 1,
            later: 2,
        });
        let mut run = run(20);
        let mut menu = ChoiceState::new([10, 11], rule).unwrap();
        for (i, price) in expected.into_iter().enumerate() {
            let slot = i % 2;
            let target = Slot(slot);
            let mut next = *menu.options();
            next[slot] = 20 + i;
            let before = run.economy().coins();
            let quote = menu.preview(target).unwrap();
            assert_eq!(quote.price, price);
            assert_eq!(quote.remaining_after, None);
            assert_eq!(menu.refresh(target, next, Some(&mut run)), Ok(quote));
            assert_eq!(run.economy().coins(), before - price);
        }
        assert_eq!(menu.used(), 9);
        let another = ChoiceState::new([4, 5], rule).unwrap();
        assert_eq!(another.preview(Slot(1)).unwrap().price, 1);
    }
}

#[test]
fn rejected_actions_keep_gold_options_and_progress_for_retry() {
    let mut run = run(2);
    let mut menu = ChoiceState::new(
        [4, 5],
        RefreshRule::single(RefreshLimit::Shared(1)).priced(RefreshPrice::Fixed(3)),
    )
    .unwrap();
    assert_eq!(
        menu.refresh(Slot(1), [6, 7], Some(&mut run)),
        Err(ChoiceError::OtherSlotChanged(0))
    );
    assert_eq!(
        menu.refresh(All, [6, 7], Some(&mut run)),
        Err(ChoiceError::WrongScope)
    );
    assert_eq!(
        menu.refresh(Slot(2), [4, 7], Some(&mut run)),
        Err(ChoiceError::UnknownSlot(2))
    );
    assert_eq!(
        menu.refresh(Slot(1), [4, 7], None),
        Err(ChoiceError::MissingRun)
    );
    assert_eq!(
        menu.refresh(Slot(1), [4, 7], Some(&mut run)),
        Err(ChoiceError::InsufficientCoins {
            price: 3,
            balance: 2
        })
    );
    assert_eq!(
        (run.economy().coins(), menu.used(), *menu.options()),
        (2, 0, [4, 5])
    );
    run.set_coins(3);
    menu.refresh(Slot(1), [4, 7], Some(&mut run)).unwrap();
    assert_eq!(run.economy().coins(), 0);
    assert_eq!(menu.preview(Slot(0)), Err(ChoiceError::Spent));
}

#[test]
fn dynamic_groups_consume_one_shared_refresh_without_mutating_a_fork() {
    let rule = RefreshRule::group(1);
    assert_eq!(
        ChoiceState::new(Vec::<u16>::new(), rule).unwrap_err(),
        ChoiceError::Empty
    );
    for count in 2..=5 {
        let mut menu = ChoiceState::new(vec![0; count].into_boxed_slice(), rule).unwrap();
        let fork = menu.clone();
        assert_eq!(menu.preview(Slot(0)), Err(ChoiceError::WrongScope));
        assert_eq!(
            menu.refresh(All, vec![2; count + 1].into_boxed_slice(), None),
            Err(ChoiceError::WrongLength)
        );
        menu.refresh(All, vec![1; count].into_boxed_slice(), None)
            .unwrap();
        assert_eq!(menu.used(), 1);
        assert_eq!(menu.preview(All), Err(ChoiceError::Spent));
        assert_eq!(fork.used(), 0);
        assert_eq!(fork.remaining(count - 1), Ok(Some(1)));
        assert_eq!(fork.options().as_ref(), vec![0; count]);
    }
}

#[test]
fn equal_replacements_consume_only_the_selected_slot() {
    let mut menu =
        ChoiceState::new([4, 5, 6], RefreshRule::single(RefreshLimit::PerSlot(2))).unwrap();
    menu.refresh(Slot(2), [4, 5, 6], None).unwrap();
    let mut fork = menu.clone();
    fork.refresh(Slot(2), [4, 5, 9], None).unwrap();
    assert_eq!(fork.preview(Slot(2)), Err(ChoiceError::Spent));
    assert_eq!(fork.remaining(0), Ok(Some(2)));
    assert_eq!(menu.remaining(2), Ok(Some(1)));
    assert_eq!(menu.options(), &[4, 5, 6]);
}
