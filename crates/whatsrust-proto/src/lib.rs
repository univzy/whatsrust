//! Native Rust messages generated from the schemas in the reference WhatsMeow checkout.

pub use buffa::{DecodeError, Message, MessageField};

mod subprotocol;
pub use subprotocol::{SubprotocolError, decode_subprotocol, encode_subprotocol};

#[allow(non_snake_case, clippy::all)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

pub use generated::*;
