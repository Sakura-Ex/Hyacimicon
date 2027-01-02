use super::*;
#[test]
fn skills_belong_to_the_character_definition() {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 2],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let character = catalog.character_id(1, 0);
    catalog.set_skill_ids(character, [14, 27]);
    assert_eq!(&*catalog.get(character).skill_ids, &[14, 27]);
    assert!(catalog.get(catalog.character_id(1, 1)).skill_ids.is_empty());
}
