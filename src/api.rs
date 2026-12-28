//! One battle from JSON inputs: what the command line and the Python module both call.
use crate::run::battle::battle;
use crate::run::battle_input::commands;
use crate::run::station::stations;
use crate::run::state_hash::StateHash;
use crate::run::trace::Trace;
use crate::memory::Overlay;
use crate::setup::pool_alloc::PoolAlloc;
use crate::setup::start_image;
use crate::setup::statics::OwnStatics;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The game tables of one content version, shared by all its battles.
pub struct Tables {
    overlay: Overlay,
    statics: Value,
}

#[derive(Clone, Copy, Default)]
pub struct Options {
    /// stop after this sub-step, whatever the battle does
    pub end: Option<u32>,
    pub trace: bool,
    /// running digests of the whole battle state: equal digests, equal battles
    pub digest: bool,
}

impl Tables {
    pub fn new(tables: &Value) -> Tables {
        Tables { overlay: Overlay::from_json(&tables["overlay"]), statics: tables["statics"].clone() }
    }

    /// `input` holds "doc", "commands", "flags", "gear", "weapons" and "stations". An internal fault is an `Err`, never
    /// a wrong result.
    pub fn run(&self, input: &Value, opt: Options) -> Result<Value, String> {
        catch_unwind(AssertUnwindSafe(|| self.battle(input, opt))).unwrap_or_else(|e| {
            crate::strict_read::enable(false);
            let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
            Err(why.unwrap_or_else(|| "internal error".into()))
        })
    }

    fn battle(&self, input: &Value, opt: Options) -> Result<Value, String> {
        let doc = &input["doc"];
        if !doc["level"].is_object() {
            return Err("the input has no \"doc\" with a \"level\"".into());
        }
        let mut cmds = commands(&input["commands"]);
        let raid = self.overlay.clone().with_hero_flags(&input["flags"]).with_hero_gear(&input["gear"])
            .with_weapons(&input["weapons"]).with_avatars(doc);
        let overlay = Overlay { kits: cmds.kits.clone(), troops: cmds.troops.clone(), ..raid };
        let statics = OwnStatics::new(&self.statics, &overlay);
        let served = Some(&input["stations"]).filter(|s| s.is_object());
        let (img, setup) = start_image(doc, &overlay, &PoolAlloc::default(), &statics, served);
        cmds.stations = served.map(stations).unwrap_or_default();
        let (mut trace, mut hash) = (opt.trace.then(Trace::default), opt.digest.then(StateHash::default));
        let mut out = battle(img, &overlay, &statics, &mut cmds, opt.end, |m, i| {
            if let Some(t) = &mut trace {
                t.step(m, i);
            }
            if let Some(h) = &mut hash {
                h.step(m, i);
            }
        });
        out["setup"] = json!(setup);
        if let Some(t) = trace {
            out["trace"] = t.to_json();
        }
        if let Some(h) = hash {
            out["digest"] = json!(h.finish(out["end"].as_u64().unwrap_or(0) as u32));
        }
        Ok(out)
    }
}
