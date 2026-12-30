mod batch;
mod cli;
mod inert_listeners;
mod input_binding;
mod linked_counter;
mod menu_forks;
mod recorded_random;
mod replay_state_checks;

const EXAMPLES: [(&str, &[u8]); 6] = [
    ("duel", include_bytes!("../examples/duel.json")),
    ("team-waves", include_bytes!("../examples/team-waves.json")),
    (
        "linked-counter",
        include_bytes!("../examples/linked-counter.json"),
    ),
    (
        "opening-summon",
        include_bytes!("../examples/opening-summon.json"),
    ),
    (
        "revival-budget",
        include_bytes!("../examples/revival-budget.json"),
    ),
    (
        "anaxa-s2-full-battle",
        include_bytes!("../examples/anaxa-s2-full-battle.json"),
    ),
];
