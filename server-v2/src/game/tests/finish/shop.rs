use super::*;

#[test]
fn actual_purchases_sample_configured_rarities_without_reusing_a_family() {
    const TRIALS: u32 = 1200;
    let mut rows = vec![];
    for boosted in [false, true] {
        for price in [150, 300, 500] {
            let mut g = room("campus", Mode::Campaign, 1);
            g.phase = "shop";
            if boosted {
                g.players.get_mut(&1).unwrap().stats.projects.push(11);
            }
            let expected = g.offer_weights(&g.players[&1], "shop", price).unwrap();
            let mut first = [0u32; 5];
            let mut all = [0u32; 5];
            g.players.get_mut(&1).unwrap().wallet = 0;
            assert_eq!(g.buy(1, g.wave, 1, price, "any"), Err("funds"));
            assert!(g.players[&1].offer.is_none());
            assert_eq!(g.players[&1].last_tx, 0);
            for tx in 1..=TRIALS {
                // Keep the build fixed so purchases differ only by their draws.
                let player = g.players.get_mut(&1).unwrap();
                player.wallet = 600;
                player.offer = None;
                g.buy(1, g.wave, tx, price, "any").unwrap();
                let player = &g.players[&1];
                assert_eq!(player.wallet, 600 - price);
                assert_eq!(player.last_tx, tx);
                let choices = &player.offer.as_ref().unwrap().choices;
                assert_eq!(choices.len(), 3);
                let mut families = std::collections::BTreeSet::new();
                for (i, id) in choices.iter().enumerate() {
                    let card = &g.catalog.cards[id];
                    let rank = ["C", "U", "R", "E", "L"]
                        .iter()
                        .position(|&rarity| rarity == card.rarity)
                        .unwrap();
                    assert!(expected[rank] > 0);
                    assert!(families.insert(g.catalog.shop[id].stat.as_str()));
                    all[rank] += 1;
                    if i == 0 {
                        first[rank] += 1;
                    }
                }
            }
            for (count, weight) in first.into_iter().zip(expected) {
                if weight == 0 {
                    assert_eq!(count, 0);
                } else {
                    let fraction = count as f32 / TRIALS as f32;
                    assert!((fraction - weight as f32 / 100.).abs() < 0.045);
                }
            }
            g.players.get_mut(&1).unwrap().offer = None;
            assert_eq!(g.buy(1, g.wave, TRIALS, price, "any"), Err("invalid_tx"));
            assert_eq!(g.players[&1].wallet, 600 - price);
            rows.push(json!([boosted, price, TRIALS, expected, first, all]));
        }
    }
    evidence("shop-rarity-purchases.json", json!(rows));
}
