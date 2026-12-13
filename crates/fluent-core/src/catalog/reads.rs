//! What a transaction reads: the names its TIR expects as arguments.
//!
//! The compiler lowers every party, environment field and parameter a
//! transaction uses into a named, lowercased TIR parameter. A TII still
//! declares every party and environment field of the protocol, so the TIR,
//! not the TII, says which of them a transaction's caller has to supply.

use std::collections::BTreeSet;

use base64::Engine as _;
use tx3_sdk::core::{TirEncoding, TirEnvelope};
use tx3_tir::encoding::{TirVersion, from_bytes};
use tx3_tir::reduce::find_params;

/// The lowercased names of the arguments the TIR in `envelope` expects.
///
/// Fails when the TIR cannot be decoded: its encoding is broken, or its
/// version is not one this build reads.
pub fn tir_params(envelope: &TirEnvelope) -> Result<BTreeSet<String>, String> {
    let bytes = match envelope.encoding {
        TirEncoding::Hex => {
            hex::decode(&envelope.content).map_err(|err| format!("the TIR is not valid hex: {err}"))
        }
        TirEncoding::Base64 => base64::engine::general_purpose::STANDARD
            .decode(&envelope.content)
            .map_err(|err| format!("the TIR is not valid base64: {err}")),
    }?;
    let version =
        TirVersion::try_from(envelope.version.as_str()).map_err(|err| format!("TIR: {err}"))?;
    let tir = from_bytes(&bytes, version).map_err(|err| format!("TIR: {err}"))?;
    Ok(find_params(&tir)
        .into_keys()
        .map(|name| name.to_lowercase())
        .collect())
}

/// A TIR envelope, hex-encoded, that reads exactly `names`, for tests.
#[cfg(test)]
pub(crate) fn tir_reading(names: &[&str]) -> serde_json::Value {
    use tx3_tir::encoding::to_bytes;
    use tx3_tir::model::core::Type;
    use tx3_tir::model::v1beta0::{Expression, Param, Tx};

    let tx = Tx {
        fees: Expression::None,
        references: names
            .iter()
            .map(|name| {
                Expression::EvalParam(Box::new(Param::ExpectValue(
                    name.to_string(),
                    Type::Address,
                )))
            })
            .collect(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        validity: None,
        mints: Vec::new(),
        burns: Vec::new(),
        adhoc: Vec::new(),
        collateral: Vec::new(),
        signers: None,
        metadata: Vec::new(),
    };
    let (bytes, _) = to_bytes(&tx);
    serde_json::json!({ "content": hex::encode(bytes), "encoding": "hex", "version": "v1beta0" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(value: serde_json::Value) -> TirEnvelope {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn reads_the_names_the_tir_expects() {
        let read = tir_params(&envelope(tir_reading(&["sender", "fee"]))).unwrap();
        assert_eq!(
            read,
            BTreeSet::from(["fee".to_string(), "sender".to_string()])
        );
    }

    #[test]
    fn base64_tirs_are_read_too() {
        let hex = tir_reading(&["sender"]);
        let bytes = hex::decode(hex["content"].as_str().unwrap()).unwrap();
        let content = base64::engine::general_purpose::STANDARD.encode(bytes);
        let read = tir_params(&envelope(serde_json::json!({
            "content": content, "encoding": "base64", "version": "v1beta0"
        })))
        .unwrap();
        assert_eq!(read, BTreeSet::from(["sender".to_string()]));
    }

    #[test]
    fn undecodable_tirs_are_errors() {
        let broken = envelope(serde_json::json!({
            "content": "zz", "encoding": "hex", "version": "v1beta0"
        }));
        assert!(tir_params(&broken).unwrap_err().contains("not valid hex"));

        let unknown = envelope(serde_json::json!({
            "content": "", "encoding": "hex", "version": "v9"
        }));
        assert!(
            tir_params(&unknown)
                .unwrap_err()
                .contains("unknown TIR version")
        );

        let empty = envelope(serde_json::json!({
            "content": "", "encoding": "hex", "version": "v1beta0"
        }));
        assert!(tir_params(&empty).is_err());
    }
}
