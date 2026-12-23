// Keep this caller fixed when changing the Lean declarations. Nothing here dispatches a call.
#![deny(unsafe_code)]

pub mod exported {
    include!(concat!(env!("OUT_DIR"), "/contract.rs"));
}

include!(env!("LEAN_RS_ADAPTERS"));

use lean_rs::abi::{ByteArray, Nat};
use lean_types::{Message, Packet};

pub fn receive(_: u64) -> Result<Nat, String> {
    Ok(Nat::default())
}

type Payload = Result<Vec<Message>, Option<Packet>>;
type ExportedPayload = Result<Vec<exported::lean_types::Message>, Option<exported::lean_types::Packet>>;

pub fn relay(value: Payload) -> Result<Payload, String> {
    Ok(value)
}

pub fn check(calls: &exported::Bindings<'_, '_>, input: Packet, output: exported::lean_types::Packet) {
    let _: ByteArray = input.large.0;
    let _: ByteArray = output.large.0;
    let _: lean_rs::LeanResult<Nat> = calls.send(0_u64);
    let _: lean_rs::LeanResult<ExportedPayload> = calls.echo(Err(None));
}

pub fn classify((code, packed): (i8, ByteArray)) -> Result<Result<Vec<u8>, i8>, String> {
    Ok(if code < 0 { Err(code) } else { Ok(packed.into()) })
}

pub fn check_direct(calls: &exported::Bindings<'_, '_>, data: ByteArray) {
    let _: lean_rs::LeanResult<Result<Vec<u8>, i8>> = calls.split(-1_i8, data);
}
