use vigil_view::{Pane, Section};

use super::pane::{Contained, HOST};

pub struct WhatRunsInContainers;

impl Section for WhatRunsInContainers {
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
        vec![Box::new(Contained)]
    }

    fn groups(&self) -> Vec<&'static str> {
        vec![HOST]
    }
}
