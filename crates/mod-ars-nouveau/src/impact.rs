//! Data-only spell impact events for the Tachyon world bridge.
//!
//! The Ars rules crate does not own entities, block storage, or damage hooks.
//! [`resolve_cast`] converts a compiled [`Cast`] and an already-clipped target
//! into typed events that the authoritative Game layer can apply. Unsupported
//! effects are deliberately omitted until their world contract is implemented.

use crate::spell::{Cast, Effect, Form};

/// A target selected by the authoritative world clip/raycast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImpactTarget {
    Entity(u64),
    Block([i32; 3]),
}

/// A supported Ars effect at a resolved impact.
#[derive(Clone, Debug, PartialEq)]
pub enum ImpactEffect {
    Harm {
        amount: f32,
        aoe: u8,
        sensitive: bool,
    },
    Heal {
        amount: f32,
    },
    Ignite {
        ticks: u32,
        radius: u8,
        sensitive: bool,
    },
    Potion {
        id: String,
        ticks: u32,
        amplifier: u8,
    },
    Launch {
        strength: f32,
    },
    Leap {
        strength: f32,
    },
    Gust {
        strength: f32,
    },
    Pull {
        strength: f32,
    },
    Blink {
        distance: f32,
    },
    Break {
        harvest_level: i8,
        radius: u8,
        depth: u8,
        silk_touch: bool,
        fortune: u8,
        sensitive: bool,
    },
}

/// One effect application request. `projectile_index` identifies which member
/// of a split projectile volley produced this request. Non-projectile casts use
/// index zero.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactEvent {
    pub target: ImpactTarget,
    pub projectile_index: u8,
    pub effect: ImpactEffect,
}

/// Number of projectile members a cast creates. Self, touch, underfoot, and
/// pantomime forms produce one effect sequence. Projectile forms produce one
/// sequence for the base projectile plus one for each split augment.
pub fn projectile_count(cast: &Cast) -> u8 {
    if cast.form == Form::Projectile {
        cast.form_modifiers.split.saturating_add(1)
    } else {
        1
    }
}

/// Converts supported effects in `cast` into authoritative impact events.
///
/// A projectile volley repeats the compiled effect sequence once per projectile
/// member. Effects that require a different target kind are skipped. For
/// example, `harm` against a block produces no event, while `break` against an
/// entity produces no event. This keeps the bridge explicit and prevents a
/// caller from accidentally applying an effect to the wrong world object.
pub fn resolve_cast(cast: &Cast, target: ImpactTarget) -> Vec<ImpactEvent> {
    let count = projectile_count(cast);
    let mut events = Vec::new();
    for projectile_index in 0..count {
        for (effect_index, effect) in cast.effects.iter().enumerate() {
            let modifiers = cast
                .effect_modifiers
                .get(effect_index)
                .copied()
                .unwrap_or_default();
            let mapped = match (effect, target) {
                (Effect::Harm(amount), ImpactTarget::Entity(_)) => Some(ImpactEffect::Harm {
                    amount: *amount,
                    aoe: modifiers.aoe,
                    sensitive: modifiers.sensitive > 0,
                }),
                (Effect::Heal(amount), ImpactTarget::Entity(_)) => {
                    Some(ImpactEffect::Heal { amount: *amount })
                }
                (
                    Effect::Ignite {
                        ticks,
                        radius,
                        sensitive,
                    },
                    _,
                ) => Some(ImpactEffect::Ignite {
                    ticks: *ticks,
                    radius: *radius,
                    sensitive: *sensitive,
                }),
                (
                    Effect::Potion {
                        id,
                        ticks,
                        amplifier,
                    },
                    ImpactTarget::Entity(_),
                ) => Some(ImpactEffect::Potion {
                    id: id.clone(),
                    ticks: *ticks,
                    amplifier: *amplifier,
                }),
                (Effect::Launch(strength), ImpactTarget::Entity(_)) => Some(ImpactEffect::Launch {
                    strength: *strength,
                }),
                (Effect::Leap(strength), ImpactTarget::Entity(_)) => Some(ImpactEffect::Leap {
                    strength: *strength,
                }),
                (Effect::Gust(strength), ImpactTarget::Entity(_)) => Some(ImpactEffect::Gust {
                    strength: *strength,
                }),
                (Effect::Pull(strength), ImpactTarget::Entity(_)) => Some(ImpactEffect::Pull {
                    strength: *strength,
                }),
                (Effect::Blink(distance), ImpactTarget::Entity(_)) => Some(ImpactEffect::Blink {
                    distance: *distance,
                }),
                (
                    Effect::Break {
                        harvest_level,
                        radius,
                        depth,
                        silk_touch,
                        fortune,
                        sensitive,
                    },
                    ImpactTarget::Block(_),
                ) => Some(ImpactEffect::Break {
                    harvest_level: *harvest_level,
                    radius: *radius,
                    depth: *depth,
                    silk_touch: *silk_touch,
                    fortune: *fortune,
                    sensitive: *sensitive,
                }),
                _ => None,
            };
            if let Some(effect) = mapped {
                events.push(ImpactEvent {
                    target,
                    projectile_index,
                    effect,
                });
            }
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spell::{Effect, Form, Modifiers};

    #[test]
    fn projectile_split_repeats_harm_for_each_projectile() {
        let cast = Cast {
            form: Form::Projectile,
            effects: vec![Effect::Harm(7.0)],
            effect_modifiers: vec![Modifiers::default()],
            form_modifiers: Modifiers {
                split: 2,
                ..Modifiers::default()
            },
            cost: 1,
        };
        assert_eq!(projectile_count(&cast), 3);
        let events = resolve_cast(&cast, ImpactTarget::Entity(42));
        assert_eq!(events.len(), 3);
        assert_eq!(
            events
                .iter()
                .map(|event| event.projectile_index)
                .collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        assert!(events.iter().all(|event| matches!(
            event.effect,
            ImpactEffect::Harm {
                amount: 7.0,
                aoe: 0,
                sensitive: false
            }
        )));
    }

    #[test]
    fn break_event_preserves_world_parameters_and_rejects_entity_target() {
        let cast = Cast {
            form: Form::Touch,
            effects: vec![Effect::Break {
                harvest_level: 4,
                radius: 2,
                depth: 3,
                silk_touch: true,
                fortune: 2,
                sensitive: true,
            }],
            effect_modifiers: vec![Modifiers::default()],
            form_modifiers: Modifiers::default(),
            cost: 1,
        };
        let events = resolve_cast(&cast, ImpactTarget::Block([4, 65, -2]));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].target, ImpactTarget::Block([4, 65, -2]));
        assert_eq!(
            events[0].effect,
            ImpactEffect::Break {
                harvest_level: 4,
                radius: 2,
                depth: 3,
                silk_touch: true,
                fortune: 2,
                sensitive: true,
            }
        );
        assert!(resolve_cast(&cast, ImpactTarget::Entity(9)).is_empty());
    }

    #[test]
    fn non_projectile_cast_has_one_event_sequence() {
        let cast = Cast {
            form: Form::SelfCast,
            effects: vec![
                Effect::Harm(5.0),
                Effect::Break {
                    harvest_level: 1,
                    radius: 0,
                    depth: 1,
                    silk_touch: false,
                    fortune: 0,
                    sensitive: false,
                },
            ],
            effect_modifiers: vec![Modifiers::default(), Modifiers::default()],
            form_modifiers: Modifiers::default(),
            cost: 1,
        };
        assert_eq!(projectile_count(&cast), 1);
        assert_eq!(resolve_cast(&cast, ImpactTarget::Entity(1)).len(), 1);
        assert_eq!(resolve_cast(&cast, ImpactTarget::Block([0, 0, 0])).len(), 1);
    }

    #[test]
    fn entity_effects_preserve_typed_parameters_and_reject_block_only_actions() {
        let cast = Cast {
            form: Form::Touch,
            effects: vec![
                Effect::Heal(4.5),
                Effect::Ignite {
                    ticks: 80,
                    radius: 1,
                    sensitive: true,
                },
                Effect::Potion {
                    id: "minecraft:slowness".into(),
                    ticks: 120,
                    amplifier: 2,
                },
                Effect::Launch(0.8),
                Effect::Leap(1.5),
                Effect::Gust(2.0),
                Effect::Pull(1.25),
                Effect::Blink(8.0),
                Effect::Break {
                    harvest_level: 2,
                    radius: 0,
                    depth: 1,
                    silk_touch: false,
                    fortune: 0,
                    sensitive: false,
                },
            ],
            effect_modifiers: vec![Modifiers::default(); 9],
            form_modifiers: Modifiers::default(),
            cost: 1,
        };
        let entity = resolve_cast(&cast, ImpactTarget::Entity(5));
        assert_eq!(entity.len(), 8);
        assert!(matches!(
            entity[0].effect,
            ImpactEffect::Heal { amount: 4.5 }
        ));
        assert!(matches!(
            entity[1].effect,
            ImpactEffect::Ignite {
                ticks: 80,
                radius: 1,
                sensitive: true
            }
        ));
        assert!(
            matches!(entity[2].effect, ImpactEffect::Potion { ref id, ticks: 120, amplifier: 2 } if id == "minecraft:slowness")
        );
        assert!(matches!(
            entity[3].effect,
            ImpactEffect::Launch { strength: 0.8 }
        ));
        assert!(matches!(
            entity[4].effect,
            ImpactEffect::Leap { strength: 1.5 }
        ));
        assert!(matches!(
            entity[5].effect,
            ImpactEffect::Gust { strength: 2.0 }
        ));
        assert!(matches!(
            entity[6].effect,
            ImpactEffect::Pull { strength: 1.25 }
        ));
        assert!(matches!(
            entity[7].effect,
            ImpactEffect::Blink { distance: 8.0 }
        ));
        assert!(
            resolve_cast(&cast, ImpactTarget::Block([0, 64, 0]))
                .iter()
                .all(|event| matches!(
                    event.effect,
                    ImpactEffect::Ignite { .. } | ImpactEffect::Break { .. }
                ))
        );
    }
}
