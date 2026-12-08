//! Identity signals (`/api/v1/identity`): [`Identity`] (`client.identity()`),
//! checked against [`IDENTITY_ROUTES`], and the shared-device helpers
//! [`is_identity_device_shared`] and [`identity_link_reasons`]; agent
//! verification and agent sessions ([`IdentityAgents`]), agent mandates
//! ([`IdentityAgentMandates`]) and user confirmation keys
//! ([`IdentityAgentConfirmationKeys`]).

mod agent_request;
mod arguments_digest;
mod client;
mod confirmation_challenge;
mod values;

pub use client::{Identity, IdentityAgentConfirmationKeys, IdentityAgentMandates, IdentityAgents};
pub use values::*;
