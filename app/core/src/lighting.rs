// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! What a board's lighting takes, and whether a change fits it.
//!
//! `set_led_param` sends what it is given. A front end offers only what the
//! board has: the window builds its controls from this table, and the
//! command line checks a change against it before sending.

use serde::Serialize;

use crate::protocol::LedParam;
use crate::registry::DeviceSpec;

#[derive(Debug, Default, PartialEq)]
pub struct LightChange {
    pub effect: Option<String>,
    pub direction: Option<String>,
    pub brightness: Option<u8>,
    pub speed: Option<u8>,
    pub colour: Option<Colour>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colour {
    Rainbow,
    Rgb(u8, u8, u8),
}

impl LightChange {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// One effect a board offers, as the Lighting page would show it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub mode: u8,
    pub name: &'static str,
    /// Takes a colour. The others are always the rainbow.
    #[serde(rename = "color")]
    pub colour: bool,
    /// Highest speed, or `None` for an effect that does not move.
    pub speed_max: Option<u8>,
    /// Directions by option index. `None` is one this board does not have.
    pub directions: Vec<Option<String>>,
}

/// What a board's lighting takes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lights {
    pub effects: Vec<Effect>,
    pub brightness_max: u8,
    /// False on a board whose lights are one colour.
    #[serde(rename = "color")]
    pub colour: bool,
}

/// `BE_MODES` and `MODE_LABELS` in `app/src/lib/lighting-modes.ts`: wire
/// number, name, takes a colour, has a speed, directions. A test holds the
/// two files together. Modes 13, 20, 21, 22 and 25 are fed by the host and
/// are in neither.
const COMMON: &[(u8, &str, bool, bool, &[&str])] = &[
    (1, "Static", true, false, &[]),
    (2, "Breathing", true, true, &[]),
    (3, "Spectrum cycle", false, true, &[]),
    (4, "Wave", true, true, &["Right", "Left", "Down", "Up"]),
    (5, "Ripple", true, true, &[]),
    (6, "Star dots", true, true, &[]),
    (7, "Flow", true, true, &["Zigzag", "Spiral"]),
    (8, "Key shadow", true, true, &[]),
    (9, "Layers", true, true, &[]),
    (10, "Sine wave", true, true, &[]),
    (11, "Spring", true, true, &["Outward", "Inward"]),
    (12, "Neon", true, true, &["Right", "Left"]),
    (14, "Radiant", true, true, &[]),
    (15, "Loop", true, true, &["CCW", "CW"]),
    (16, "Color grid", true, true, &[]),
    (17, "Snowfall", true, true, &[]),
    (18, "Meteor", true, true, &[]),
    (19, "Silent snow", true, true, &[]),
];

/// Effects only some boards' own tables name.
const EXTRA_NAMES: &[(u8, &str)] = &[(23, "Train"), (24, "Endless")];

/// The wire carries speed 0..=4 whatever a vendor slider claims.
pub const SPEED_MAX: u8 = 4;

fn effect_name(mode: u8) -> Option<&'static str> {
    COMMON
        .iter()
        .map(|e| (e.0, e.1))
        .chain(EXTRA_NAMES.iter().copied())
        .find(|(m, _)| *m == mode)
        .map(|(_, name)| name)
}

/// The board's own table when the registry has one, else the common set:
/// `modesFor` on the Lighting page.
pub fn lights(spec: &DeviceSpec) -> Lights {
    match &spec.light {
        None => Lights {
            effects: COMMON
                .iter()
                .map(|&(mode, name, colour, speed, dirs)| Effect {
                    mode,
                    name,
                    colour,
                    speed_max: speed.then_some(SPEED_MAX),
                    directions: dirs.iter().map(|d| Some(d.to_string())).collect(),
                })
                .collect(),
            brightness_max: 4,
            colour: true,
        },
        Some(table) => Lights {
            effects: table
                .effects
                .iter()
                .filter_map(|e| {
                    Some(Effect {
                        mode: e.mode,
                        name: effect_name(e.mode)?,
                        colour: e.rgb,
                        speed_max: e.speed_max.map(|s| s.min(SPEED_MAX)),
                        directions: e.options.clone().unwrap_or_default(),
                    })
                })
                .collect(),
            brightness_max: table.brightness_max.max(1),
            colour: table.rgb,
        },
    }
}

/// Lower case letters and digits only, so "Spectrum cycle", "spectrum-cycle"
/// and "spectrumcycle" are one name.
fn fold(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn list_effects(lights: &Lights) -> String {
    lights
        .effects
        .iter()
        .map(|e| format!("{} {}", e.mode, e.name))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn list_directions(effect: &Effect) -> String {
    effect
        .directions
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.as_ref().map(|d| format!("{i} {d}")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The lighting after `change`, or why this board will not take it. Nothing
/// outside what the Lighting page offers for the board gets through.
pub fn apply(lights: &Lights, now: LedParam, change: &LightChange) -> Result<LedParam, String> {
    let mut p = now;
    if let Some(want) = &change.effect {
        let found = match want.parse::<u8>() {
            Ok(n) => lights.effects.iter().find(|e| e.mode == n),
            Err(_) => lights
                .effects
                .iter()
                .find(|e| fold(e.name) == fold(want) && !fold(want).is_empty()),
        };
        let effect = found.ok_or_else(|| {
            format!(
                "This keyboard has no effect {want}. It has: {}.",
                list_effects(lights)
            )
        })?;
        if effect.mode != p.mode {
            p.mode = effect.mode;
            // The page starts a newly picked effect on its first direction.
            p.option = effect
                .directions
                .iter()
                .position(Option::is_some)
                .unwrap_or(0) as u8;
        }
    }
    let effect = lights.effects.iter().find(|e| e.mode == p.mode);
    let named = effect.map(|e| e.name).unwrap_or("The effect on show");

    if let Some(b) = change.brightness {
        if b > lights.brightness_max {
            return Err(format!(
                "Brightness goes from 0 to {} on this keyboard.",
                lights.brightness_max
            ));
        }
        p.brightness = b;
    }
    if let Some(s) = change.speed {
        let max = match effect {
            Some(e) => e
                .speed_max
                .ok_or_else(|| format!("{named} has no speed."))?,
            None => SPEED_MAX,
        };
        if s > max {
            return Err(format!("Speed goes from 0 to {max} for {named}."));
        }
        p.speed = s;
    }
    if let Some(want) = &change.direction {
        let effect = effect.ok_or("Pick an effect with --effect before a direction.")?;
        let index = match want.parse::<usize>() {
            Ok(i) => Some(i),
            Err(_) => effect
                .directions
                .iter()
                .position(|d| d.as_ref().is_some_and(|d| fold(d) == fold(want))),
        };
        match index.filter(|&i| matches!(effect.directions.get(i), Some(Some(_)))) {
            Some(i) => p.option = i as u8,
            None if effect.directions.iter().all(Option::is_none) => {
                return Err(format!("{named} has no directions."))
            }
            None => {
                return Err(format!(
                    "{named} has no direction {want}. It has: {}.",
                    list_directions(effect)
                ))
            }
        }
    }
    match change.colour {
        None => {}
        Some(_) if !lights.colour => {
            return Err("This keyboard's lights are one color.".into());
        }
        Some(Colour::Rainbow) => p.dazzle = true,
        Some(Colour::Rgb(r, g, b)) => {
            if effect.is_some_and(|e| !e.colour) {
                return Err(format!("{named} takes no color."));
            }
            (p.r, p.g, p.b) = (r, g, b);
            p.dazzle = false;
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;

    fn lit() -> LedParam {
        LedParam {
            mode: 4,
            speed: 2,
            brightness: 3,
            option: 1,
            dazzle: false,
            r: 0,
            g: 200,
            b: 200,
        }
    }

    /// A board the registry has no light table for.
    fn bare() -> DeviceSpec {
        let mut spec = registry::by_id(1379).expect("the RT100");
        spec.light = None;
        spec
    }

    #[test]
    fn the_common_set_matches_the_lighting_page() {
        let ts = include_str!("../../src/lib/lighting-modes.ts");
        let mut seen = 0;
        for line in ts.lines() {
            let Some(rest) = line.trim().strip_prefix("{ value: ") else {
                continue;
            };
            let (mode, rest) = rest.split_once(", label: \"").expect("a label");
            let (name, rest) = rest.split_once('"').expect("a closing quote");
            let mode: u8 = mode.parse().expect("a wire number");
            let ours = COMMON
                .iter()
                .find(|e| e.0 == mode)
                .unwrap_or_else(|| panic!("mode {mode} is on the page and not here"));
            assert_eq!(ours.1, name);
            assert_eq!(ours.2, !rest.contains("noColor: true"), "{name}");
            assert_eq!(ours.3, !rest.contains("noSpeed: true"), "{name}");
            let dirs: Vec<&str> = match rest.split_once("options: [") {
                Some((_, o)) => o
                    .split_once(']')
                    .expect("a closing bracket")
                    .0
                    .split(',')
                    .map(|d| d.trim().trim_matches('"'))
                    .collect(),
                None => vec![],
            };
            assert_eq!(ours.4, dirs.as_slice(), "{name}");
            seen += 1;
        }
        assert_eq!(seen, COMMON.len());
        for (mode, name) in EXTRA_NAMES {
            assert!(ts.contains(&format!("[{mode}, \"{name}\"]")), "{name}");
        }
    }

    #[test]
    fn a_board_without_a_table_gets_the_common_set() {
        let common = lights(&bare());
        assert_eq!(common.effects.len(), COMMON.len());
        assert_eq!(common.brightness_max, 4);
        assert!(common.colour);
        assert_eq!(common.effects[0].speed_max, None);
        assert_eq!(common.effects[1].speed_max, Some(4));
    }

    #[test]
    fn a_board_with_a_table_gets_only_its_own_effects() {
        let l = lights(&registry::by_id(149).expect("the LK67"));
        assert_eq!(l.brightness_max, 6);
        let modes: Vec<u8> = l.effects.iter().map(|e| e.mode).collect();
        assert_eq!(modes, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16]);
        assert!(apply(
            &l,
            lit(),
            &LightChange {
                effect: Some("17".into()),
                ..Default::default()
            }
        )
        .unwrap_err()
        .contains("has no effect 17"));
        assert!(apply(
            &l,
            lit(),
            &LightChange {
                brightness: Some(6),
                ..Default::default()
            }
        )
        .is_ok());
    }

    #[test]
    fn changes_stay_inside_what_the_page_offers() {
        let l = lights(&bare());
        let change = |c: LightChange| apply(&l, lit(), &c);

        // A new effect starts on its first direction; the same one keeps its own.
        let p = change(LightChange {
            effect: Some("Spectrum-Cycle".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!((p.mode, p.option), (3, 0));
        let p = change(LightChange {
            effect: Some("4".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!((p.mode, p.option), (4, 1));

        let p = change(LightChange {
            direction: Some("up".into()),
            colour: Some(Colour::Rgb(1, 2, 3)),
            ..Default::default()
        })
        .unwrap();
        assert_eq!((p.option, p.r, p.g, p.b, p.dazzle), (3, 1, 2, 3, false));
        assert!(
            change(LightChange {
                colour: Some(Colour::Rainbow),
                ..Default::default()
            })
            .unwrap()
            .dazzle
        );

        for (bad, says) in [
            (
                LightChange {
                    effect: Some("13".into()),
                    ..Default::default()
                },
                "has no effect 13",
            ),
            (
                LightChange {
                    effect: Some("disco".into()),
                    ..Default::default()
                },
                "has no effect disco",
            ),
            (
                LightChange {
                    brightness: Some(5),
                    ..Default::default()
                },
                "Brightness goes from 0 to 4",
            ),
            (
                LightChange {
                    speed: Some(5),
                    ..Default::default()
                },
                "Speed goes from 0 to 4 for Wave",
            ),
            (
                LightChange {
                    effect: Some("static".into()),
                    speed: Some(1),
                    ..Default::default()
                },
                "Static has no speed",
            ),
            (
                LightChange {
                    direction: Some("4".into()),
                    ..Default::default()
                },
                "Wave has no direction 4. It has: 0 Right, 1 Left, 2 Down, 3 Up.",
            ),
            (
                LightChange {
                    effect: Some("ripple".into()),
                    direction: Some("0".into()),
                    ..Default::default()
                },
                "Ripple has no directions",
            ),
            (
                LightChange {
                    effect: Some("3".into()),
                    colour: Some(Colour::Rgb(1, 2, 3)),
                    ..Default::default()
                },
                "Spectrum cycle takes no color",
            ),
        ] {
            let err = change(bad).unwrap_err();
            assert!(err.contains(says), "{err}");
        }
    }

    #[test]
    fn a_missing_direction_is_not_offered() {
        let l = Lights {
            effects: vec![Effect {
                mode: 4,
                name: "Wave",
                colour: true,
                speed_max: Some(4),
                directions: vec![None, None, Some("Down".into()), Some("Up".into())],
            }],
            brightness_max: 4,
            colour: true,
        };
        let from = LedParam { mode: 1, ..lit() };
        let p = apply(
            &l,
            from,
            &LightChange {
                effect: Some("wave".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p.option, 2);
        assert!(apply(
            &l,
            lit(),
            &LightChange {
                direction: Some("0".into()),
                ..Default::default()
            }
        )
        .unwrap_err()
        .contains("It has: 2 Down, 3 Up."));
    }
}
