use super::{ChamberVault, VaultReward::*};
use crate::items::EquipmentBoxKind::*;

#[test]
fn sampled_screen_before_and_after_one_refresh() {
    // BV1B1Wy6XECy 00:48 与 00:54 的实机截图。
    let draw = |rolls: &[usize]| {
        let mut it = rolls.iter().copied();
        let v = ChamberVault::draw(&mut |n| {
            let k = it.next().unwrap();
            assert!(k < n);
            k
        });
        assert_eq!(it.next(), None);
        v.offers
    };
    assert_eq!(
        draw(&[19, 0, 0, 0]),
        [Boxes(StarEmblem, 2), Coins(8), Coins(8), Refreshes(4)]
    );
    assert_eq!(
        draw(&[0, 0, 2, 2, 2]),
        [Coins(30), Coins(8), Refreshes(4), Equipment(350203)]
    );
    assert_eq!(
        draw(&[6, 2, 2, 2, 0, 0]),
        [
            Refreshes(15),
            Refreshes(4),
            Equipment(350201),
            Equipment(350201)
        ]
    );
}

#[test]
fn first_slot_and_side_limits_hold_for_every_draw_path() {
    let mut histogram = [0; 5];
    for i in 0..21 {
        let mut first = Some(i);
        let v = ChamberVault::draw(&mut |_| first.take().unwrap_or(0));
        let idx = match v.offers[0] {
            Coins(30) => 0,
            Refreshes(15) => 1,
            Boxes(Privilege, 1) => 2,
            Equipment(350701) => 3,
            Boxes(StarEmblem, 2) => 4,
            _ => panic!(),
        };
        histogram[idx] += 1;
    }
    assert_eq!(histogram, [6, 6, 4, 3, 2]);
    for i in 0..512 {
        let mut code = i * 8;
        let v = ChamberVault::draw(&mut |n| {
            let v = (code % 8) % n;
            code /= 8;
            v
        });
        let side = &v.offers[1..];
        assert!(side.iter().filter(|&&x| x == Coins(8)).count() <= 2);
        assert!(side.iter().filter(|&&x| x == Refreshes(4)).count() <= 1);
        assert!(side.iter().all(
            |&x| matches!(x, Coins(8)|Refreshes(4)|Equipment(350201..=350203|350205..=350208))
        ));
    }
}
