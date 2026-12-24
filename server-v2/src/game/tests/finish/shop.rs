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

#[test]
fn actual_shop_filters_at_five_natural_build_milestones_for_solo_and_team() {
    const TRIALS: u32 = 240;
    let mut rows = vec![];
    for size in [1, 8] {
        let mut g = room("twin", Mode::Campaign, size);
        for completed in 0..=32 {
            g.wave = completed + 1;
            if [0, 5, 12, 20, 32].contains(&completed) {
                g.phase = "shop";
                for id in 1..=size as u32 {
                    for price in [150, 300, 500] {
                        for focus in ["any", "attack", "defense", "special"] {
                            let p = &g.players[&id];
                            let build = g.catalog.build(
                                CLASSES[p.class.unwrap()],
                                size,
                                p.levels.iter().map(|(key, &n)| (key.as_str(), n)).collect(),
                            );
                            let weights = g.offer_weights(p, "shop", price).unwrap();
                            let mut families = std::collections::BTreeSet::new();
                            let mut eligible = [false; 5];
                            let rank = |rarity: &str| {
                                ["C", "U", "R", "E", "L"]
                                    .iter()
                                    .position(|&r| r == rarity)
                                    .unwrap()
                            };
                            let group = |stat: &str| match stat {
                                "common.primary_rate"
                                | "common.damage"
                                | "common.secondary_haste" => "attack",
                                s if s.starts_with("common.") => "defense",
                                _ => "special",
                            };
                            for c in g.catalog.cards.values().filter(|c| {
                                g.catalog.eligible(&c.id, "shop", &build) && g.supported(&c.id)
                            }) {
                                let stat = g.catalog.shop[&c.id].stat.as_str();
                                let r = rank(&c.rarity);
                                if weights[r] > 0 && (focus == "any" || group(stat) == focus) {
                                    families.insert(stat);
                                    eligible[r] = true;
                                }
                            }
                            let denominator: u32 = weights
                                .iter()
                                .zip(eligible)
                                .filter(|(_, ok)| *ok)
                                .map(|(w, _)| *w)
                                .sum();
                            let expected: Vec<_> = weights
                                .iter()
                                .zip(eligible)
                                .map(|(w, ok)| {
                                    if ok {
                                        f64::from(*w) / f64::from(denominator)
                                    } else {
                                        0.
                                    }
                                })
                                .collect();
                            let enough = families.len() >= 3;
                            let trials = if enough && focus == "any" { TRIALS } else { 1 };
                            let mut hits = [0u32; 5];
                            for _ in 0..trials {
                                let p = g.players.get_mut(&id).unwrap();
                                p.wallet = 600;
                                p.confirmed = false;
                                p.offer = None;
                                let tx = p.last_tx + 1;
                                let result = g.buy(id, g.wave, tx, price, focus);
                                let p = &g.players[&id];
                                if !enough {
                                    assert_eq!(result, Err("pool"));
                                    assert_eq!((p.wallet, p.last_tx), (600, tx - 1));
                                    assert!(p.offer.is_none());
                                    continue;
                                }
                                result.unwrap();
                                assert_eq!((p.wallet, p.last_tx), (600 - price, tx));
                                let choices = &p.offer.as_ref().unwrap().choices;
                                assert_eq!(choices.len(), 3);
                                let mut seen = std::collections::BTreeSet::new();
                                for key in choices {
                                    let stat = g.catalog.shop[key].stat.as_str();
                                    assert!(focus == "any" || group(stat) == focus);
                                    assert!(seen.insert(stat));
                                    assert!(eligible[rank(&g.catalog.cards[key].rarity)]);
                                }
                                hits[rank(&g.catalog.cards[&choices[0]].rarity)] += 1;
                            }
                            if trials == TRIALS {
                                for (n, expected) in hits.into_iter().zip(&expected) {
                                    let fraction = f64::from(n) / f64::from(trials);
                                    assert!((fraction - expected).abs() < 0.13);
                                }
                            }
                            rows.push(json!({"completed":completed,"size":size,"class":CLASSES[g.players[&id].class.unwrap()],
                                "price":price,"focus":focus,"enough":enough,"trials":trials,"expected":expected,"first":hits}));
                            g.players.get_mut(&id).unwrap().offer = None;
                        }
                    }
                }
            }
            if completed < 32 {
                g.rewards();
                for id in 1..=size as u32 {
                    let offer = g.players[&id].offer.as_ref().unwrap();
                    let key = offer.choices[0].clone();
                    g.choose(id, offer.id, key).unwrap();
                }
                // A live ballot no longer gates the inter-wave shop. Finish
                // it explicitly before the next synthetic milestone; an
                // unresolved earlier ballot can otherwise elect the discount
                // project by default and invalidate this full-price sample.
                if g.run.vote_wave != 0 {
                    let wave = g.run.vote_wave;
                    let project = *g.run.ballot.iter().find(|&&i| i != 10).unwrap();
                    for id in 1..=size as u32 {
                        g.vote(id, wave, project).unwrap();
                    }
                    g.step();
                    assert!(g.run.ballot.is_empty());
                    assert!(g.players.values().all(|p| p.project(10) == 0.));
                }
            }
        }
    }
    assert_eq!(rows.len(), 540);
    evidence("shop-natural-milestones.json", json!(rows));
}

#[test]
fn insufficient_shop_families_never_commit_a_transaction() {
    // Fault-inject only the test catalog, not the live card pool. Verify a
    // valid focus with fewer than three distinct families, then an empty
    // focus. No payment, partial offer or transaction ID may be committed.
    let mut g = room("twin", Mode::Campaign, 1);
    g.phase = "shop";
    let p = g.players.get_mut(&1).unwrap();
    p.wallet = 600;
    p.offer = None;
    let before = g.next;
    g.catalog
        .cards
        .retain(|key, _| key == "common.shop.001" || key == "common.shop.002");
    for focus in ["attack", "defense", "special"] {
        assert_eq!(g.buy(1, g.wave, 1, 150, focus), Err("pool"));
        let p = &g.players[&1];
        assert_eq!(p.wallet, 600);
        assert_eq!(p.last_tx, 0);
        assert!(p.offer.is_none());
        assert_eq!(g.next, before);
    }
}
