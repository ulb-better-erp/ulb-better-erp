//! Bundle `ai-agent` (CHT-09): the configured agent in the chat. It reads
//! through bundle commands as tools and turns every writing command into a
//! proposal a person confirms (`okf/requirements/cht/CHT-09.md`).

pub mod audience;
pub mod cards;
pub mod rules;
pub mod settings;
