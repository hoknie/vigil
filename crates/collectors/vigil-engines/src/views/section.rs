use vigil_view::{Pane, Section};

use super::pane::Of;
use crate::types::{Engine, List};

pub struct WhatTheEnginesHold;

impl Section for WhatTheEnginesHold {
    fn name(&self) -> &'static str {
        "virtualization"
    }

    fn title(&self) -> &'static str {
        "Virtualization"
    }

    fn holds(&self) -> &'static str {
        "containers and guests"
    }

    fn panes(&self) -> Vec<Box<dyn Pane>> {
        Engine::ALL
            .into_iter()
            .flat_map(|engine| {
                List::of(engine)
                    .into_iter()
                    .map(move |list| Box::new(Of::new(engine, list)) as Box<dyn Pane>)
            })
            .collect()
    }

    fn groups(&self) -> Vec<&'static str> {
        Engine::ALL.into_iter().map(Engine::name).collect()
    }
}
