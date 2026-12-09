//! Remote control: phone talks to the PC through an end-to-end encrypted relay.

// used by the remote worker (next tasks)
#[allow(dead_code)]
pub mod crypto;

// used by the remote worker (next tasks)
#[allow(dead_code)]
pub mod protocol;

// used by the app (next tasks)
#[allow(dead_code)]
pub mod relay;

// used by the app (next tasks)
#[allow(dead_code)]
pub mod worker;

// used by the remote worker (next tasks)
#[allow(dead_code)]
pub mod settings_msg;

pub mod secret_store;

#[cfg(test)]
mod e2e_tests;
