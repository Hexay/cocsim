//! A run's commands and per-raid inputs, read from JSON files.
use super::battle_army::Army;
use super::birth::PlaceCmd;
use super::cmd::{AbilityCmd, Commands};
use super::battle_log::{LogCmd, LogKind};
use super::portal::Payload;
use crate::hero_kit::kits;
use crate::squad_place::squads;
use serde_json::Value;

fn int(v: &Value) -> Option<i32> {
    v.as_i64().map(|x| x as i32)
}

fn uint(v: &Value) -> Option<u32> {
    v.as_u64().map(|x| x as u32)
}

/// The rows of list `v` that `f` reads (none when `v` is no list).
fn rows<T>(v: &Value, f: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    v.as_array().map(|a| a.iter().filter_map(f).collect()).unwrap_or_default()
}

/// The windows JSON's commands; `stations` are the caller's.
pub fn commands(w: &Value) -> Commands {
    let pair = |c: &Value| Some((uint(&c[0])?, int(&c[1])?));
    Commands {
        abilities: rows(&w["abilities"], |c| Some(AbilityCmd { sub: uint(&c[0])?, hero: uint(&c[1])? })),
        places: rows(&w["places"], |c| Some(PlaceCmd { sub: uint(&c[0])?, ct: int(&c[1])?, data: uint(&c[2])?,
                                                       x: int(&c[3])?, y: int(&c[4])?, level: int(&c[5])? })),
        log: rows(&w["log"], |c| Some(LogCmd { sub: uint(&c[0])?, kind: LogKind::from_code(c[1].as_i64()?)?,
                                               data: uint(&c[2])?, lvl: int(&c[3])? })),
        cc: rows(&w["cc"], pair),
        troops: rows(&w["troops"], pair),
        payload: Payload {
            units: rows(&w["payload"]["units"], |u| Some((uint(&u[0])?, int(&u[1])?, int(&u[2])?))),
            capacity: int(&w["payload"]["capacity"]).unwrap_or(0),
        },
        reveal: rows(&w["reveal"], uint),
        reveal_objs: rows(&w["reveal_objs"], |c| Some((uint(&c[0])?, c[1].clone()))),
        kits: kits(&w["kits"]),
        squads: squads(&w["squads"]),
        army: Army::from_json(&w["army"]),
        surrender: uint(&w["surrender"]),
        ..Default::default()
    }
}
